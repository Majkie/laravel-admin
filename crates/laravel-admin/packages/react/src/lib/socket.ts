import { router } from '@inertiajs/react';
import { csrfHeaders, reconnectDelay, setSocketId, socketId, socketTarget } from '@laravel-admin/core';
import type { LiveBroadcast } from '@laravel-admin/core';

type Handler = (payload: never) => void;

interface EchoChannel {
    listen: (event: string, callback: Handler) => EchoChannel;
    stopListening: (event: string, callback?: Handler) => EchoChannel;
    subscribed: (callback: () => void) => EchoChannel;
    error: (callback: () => void) => EchoChannel;
    listenForWhisper: (event: string, callback: Handler) => EchoChannel;
    stopListeningForWhisper: (event: string, callback?: Handler) => EchoChannel;
    whisper: (event: string, payload: unknown) => EchoChannel;
    here: (callback: (members: { id: string | number }[]) => void) => EchoChannel;
    joining: (callback: (member: { id: string | number }) => void) => EchoChannel;
    leaving: (callback: (member: { id: string | number }) => void) => EchoChannel;
}

interface EchoClient {
    private: (name: string) => EchoChannel;
    join: (name: string) => EchoChannel;
    leave: (name: string) => void;
    disconnect: () => void;
    socketId: () => string | undefined;
    connector: {
        pusher: {
            connection: {
                bind: (event: string, callback: (states: { current: string }) => void) => void;
                connect: () => void;
            };
        };
    };
}

interface Room {
    here: (members: { id: string | number }[]) => void;
    joining: (member: never) => void;
    leaving: (member: never) => void;
}

interface Entry {
    kind: 'private' | 'presence';
    refs: number;
    subscribed: boolean;
    channel: EchoChannel | null;
    linger: number | undefined;
    members: { id: string | number }[];
    rooms: Set<Room>;
}

export interface PresenceHandlers<Member> {
    here: (members: Member[]) => void;
    joining: (member: Member) => void;
    leaving: (member: Member) => void;
    whispers?: Record<string, (payload: never) => void>;
}

export interface PresenceRoom {
    whisper: (event: string, payload: unknown) => void;
    leave: () => void;
}

export interface Socket {
    listen: (channel: string, events: Record<string, (payload: never) => void>) => () => void;
    join: <Member>(channel: string, handlers: PresenceHandlers<Member>) => PresenceRoom;
    healthy: (channels?: readonly string[]) => boolean;
    subscribe: (listener: () => void) => () => void;
    onReconnect: (listener: () => void) => () => void;
    release: () => void;
}

const LOST = new Set(['unavailable', 'disconnected', 'failed']);
const CHANNEL_LINGER = 2000;
const SOCKET_LINGER = 5000;

const sockets = new Map<string, Connection>();
let carriesSocketId = false;

function carrySocketId() {
    if (carriesSocketId || typeof window === 'undefined') return;
    carriesSocketId = true;
    router.on('before', (event) => {
        const id = socketId();
        if (id !== null) event.detail.visit.headers['X-Socket-ID'] = id;
    });
}

class Connection {
    private refs = 0;
    private echo: EchoClient | null = null;
    private connected = false;
    private everConnected = false;
    private closed = false;
    private attempt = 0;
    private timer: number | undefined;
    private linger: number | undefined;
    private readonly entries = new Map<string, Entry>();
    private readonly listeners = new Set<() => void>();
    private readonly reconnects = new Set<() => void>();
    private readonly waiting: ((echo: EchoClient) => void)[] = [];

    constructor(
        private readonly id: string,
        private readonly config: LiveBroadcast,
    ) {
        void this.open().catch(() => this.notify());
    }

    retain(): Socket {
        this.refs += 1;
        window.clearTimeout(this.linger);
        let released = false;
        return {
            listen: (channel, events) => this.listen(channel, events),
            join: (channel, handlers) => this.join(channel, handlers),
            healthy: (channels) => this.healthy(channels),
            subscribe: (listener) => {
                this.listeners.add(listener);
                return () => this.listeners.delete(listener);
            },
            onReconnect: (listener) => {
                this.reconnects.add(listener);
                return () => this.reconnects.delete(listener);
            },
            release: () => {
                if (released) return;
                released = true;
                this.refs -= 1;
                if (this.refs === 0) this.linger = window.setTimeout(() => this.close(), SOCKET_LINGER);
            },
        };
    }

    private async open() {
        const [{ default: Echo }, { default: Pusher }] = await Promise.all([
            import('laravel-echo'),
            import('pusher-js'),
        ]);
        if (this.closed) return;
        const target = socketTarget(this.config);
        const echo = new Echo({
            broadcaster: 'reverb',
            Pusher,
            key: this.config.key,
            wsHost: target.host,
            wsPort: target.port,
            wssPort: target.port,
            forceTLS: target.tls,
            enabledTransports: ['ws', 'wss'],
            authEndpoint: this.config.authEndpoint,
            auth: { headers: csrfHeaders() },
            namespace: false,
        } as never) as unknown as EchoClient;
        this.echo = echo;
        carrySocketId();

        const connection = echo.connector.pusher.connection;
        connection.bind('state_change', ({ current }) => {
            if (this.closed) return;
            if (current === 'connected') {
                window.clearTimeout(this.timer);
                this.attempt = 0;
                this.connected = true;
                setSocketId(echo.socketId() ?? null);
                if (this.everConnected) for (const listener of this.reconnects) listener();
                this.everConnected = true;
            } else {
                this.connected = false;
                if (LOST.has(current)) {
                    for (const entry of this.entries.values()) entry.subscribed = false;
                    if (current !== 'failed') {
                        window.clearTimeout(this.timer);
                        this.timer = window.setTimeout(
                            () => connection.connect(),
                            reconnectDelay(this.attempt++, Math.random()),
                        );
                    }
                }
            }
            this.notify();
        });

        for (const run of this.waiting.splice(0)) run(echo);
    }

    private ready(run: (echo: EchoClient) => void) {
        if (this.echo) run(this.echo);
        else this.waiting.push(run);
    }

    private notify() {
        for (const listener of this.listeners) listener();
    }

    private enter(name: string, kind: Entry['kind']): Entry {
        const existing = this.entries.get(name);
        if (existing) {
            window.clearTimeout(existing.linger);
            existing.refs += 1;
            return existing;
        }
        const entry: Entry = {
            kind,
            refs: 1,
            subscribed: false,
            channel: null,
            linger: undefined,
            members: [],
            rooms: new Set(),
        };
        this.entries.set(name, entry);
        this.ready((echo) => {
            if (this.entries.get(name) !== entry) return;
            entry.channel = (kind === 'presence' ? echo.join(name) : echo.private(name))
                .subscribed(() => {
                    entry.subscribed = true;
                    this.notify();
                })
                .error(() => {
                    entry.subscribed = false;
                    this.notify();
                });
            if (kind === 'presence') this.track(entry, entry.channel);
        });
        return entry;
    }

    private track(entry: Entry, channel: EchoChannel) {
        channel
            .here((members) => {
                entry.members = members;
                for (const room of entry.rooms) room.here(members);
            })
            .joining((member: { id: string | number }) => {
                entry.members = [...entry.members.filter((other) => other.id !== member.id), member];
                for (const room of entry.rooms) room.joining(member as never);
            })
            .leaving((member: { id: string | number }) => {
                entry.members = entry.members.filter((other) => other.id !== member.id);
                for (const room of entry.rooms) room.leaving(member as never);
            });
    }

    private exit(name: string, entry: Entry) {
        entry.refs -= 1;
        if (entry.refs > 0) return;
        entry.linger = window.setTimeout(() => {
            if (entry.refs > 0 || this.entries.get(name) !== entry) return;
            this.entries.delete(name);
            this.echo?.leave(name);
            this.notify();
        }, CHANNEL_LINGER);
    }

    private listen(name: string, events: Record<string, Handler>): () => void {
        const entry = this.enter(name, 'private');
        let stopped = false;
        this.ready(() => {
            if (stopped) return;
            for (const [event, handler] of Object.entries(events)) entry.channel?.listen(event, handler);
        });
        return () => {
            if (stopped) return;
            stopped = true;
            for (const [event, handler] of Object.entries(events)) entry.channel?.stopListening(event, handler);
            this.exit(name, entry);
        };
    }

    private join<Member>(name: string, handlers: PresenceHandlers<Member>): PresenceRoom {
        const entry = this.enter(name, 'presence');
        let left = false;
        const whispers = Object.entries(handlers.whispers ?? {});
        const room: Room = {
            here: (members) => handlers.here(members as Member[]),
            joining: (member) => handlers.joining(member as Member),
            leaving: (member) => handlers.leaving(member as Member),
        };
        entry.rooms.add(room);
        if (entry.members.length > 0) room.here(entry.members);
        this.ready(() => {
            if (left) return;
            for (const [event, handler] of whispers) entry.channel?.listenForWhisper(event, handler);
        });
        return {
            whisper: (event, payload) => {
                if (!left && entry.subscribed && this.connected) entry.channel?.whisper(event, payload);
            },
            leave: () => {
                if (left) return;
                left = true;
                entry.rooms.delete(room);
                for (const [event, handler] of whispers) entry.channel?.stopListeningForWhisper(event, handler);
                this.exit(name, entry);
            },
        };
    }

    private healthy(channels?: readonly string[]): boolean {
        if (!this.connected) return false;
        return (channels ?? []).every((name) => this.entries.get(name)?.subscribed === true);
    }

    private close() {
        if (this.refs > 0 || this.closed) return;
        this.closed = true;
        window.clearTimeout(this.timer);
        for (const entry of this.entries.values()) window.clearTimeout(entry.linger);
        sockets.delete(this.id);
        setSocketId(null);
        this.echo?.disconnect();
    }
}

export function openSocket(config: LiveBroadcast): Socket {
    const id = `${config.key}|${config.endpoint}|${config.authEndpoint}`;
    let connection = sockets.get(id);
    if (!connection) {
        connection = new Connection(id, config);
        sockets.set(id, connection);
    }
    return connection.retain();
}
