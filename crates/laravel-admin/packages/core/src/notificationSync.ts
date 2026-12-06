import type { AdminNotification, NotificationsBroadcast, StoredNotification } from './types';

export const NOTIFICATION_EVENTS = {
    created: '.notification.created',
    broadcast: '.notification.broadcast',
    read: '.notification.read',
    deleted: '.notification.deleted',
} as const;

export interface InboxState {
    items: StoredNotification[];
    unread: number;
}

export function mergeCreated(items: StoredNotification[], incoming: StoredNotification): StoredNotification[] {
    if (items.some((item) => item.id === incoming.id)) return items;
    const next = [...items, incoming];
    next.sort((a, b) => b.id - a.id);
    return next;
}

export function applyRead(items: StoredNotification[], id: number | null, readAt: string): StoredNotification[] {
    return items.map((item) => (item.readAt === null && (id === null || item.id === id) ? { ...item, readAt } : item));
}

export function applyDeleted(items: StoredNotification[], id: number | null): StoredNotification[] {
    return id === null ? [] : items.filter((item) => item.id !== id);
}

export function isNew(seen: Set<number>, items: StoredNotification[], id: number): boolean {
    if (seen.has(id) || items.some((item) => item.id === id)) return false;
    seen.add(id);
    return true;
}

export function reconnectDelay(attempt: number, jitter = 0): number {
    const base = Math.min(30_000, 1000 * 2 ** Math.min(attempt, 5));
    return Math.round(base * (0.75 + 0.25 * jitter));
}

export function shouldPoll(pollInterval: number | null, socketHealthy: boolean): boolean {
    return pollInterval !== null && pollInterval > 0 && !socketHealthy;
}

export interface SocketTarget {
    host: string;
    port: number;
    tls: boolean;
}

export function socketTarget(broadcast: Pick<NotificationsBroadcast, 'endpoint'>): SocketTarget {
    const url = new URL(broadcast.endpoint);
    const tls = url.protocol === 'https:';
    return { host: url.hostname, port: url.port === '' ? (tls ? 443 : 80) : Number(url.port), tls };
}

export function ephemeral(notification: AdminNotification): AdminNotification {
    const { title, body, status, icon, duration, persistent, actions } = notification;
    return { title, body, status, icon, duration, persistent, actions };
}
