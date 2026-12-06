import { usePage } from '@inertiajs/react';
import { LIVE_EVENT, shouldPoll } from '@laravel-admin/core';
import type { AdminShared, LiveEvent, LiveShared } from '@laravel-admin/core';
import { useCallback, useEffect, useRef, useState } from 'react';
import { useSocket, useSocketHealth } from '../../hooks/useSocket';
import { queueReload } from './reloader';

export function useLiveShared(): LiveShared | null {
    return usePage<{ admin?: AdminShared }>().props.admin?.live ?? null;
}

export interface LiveOptions {
    channels: readonly string[];
    props: (event: LiveEvent | null) => readonly string[];
    onEvent?: (event: LiveEvent) => void;
}

export function useLiveReload({ channels, props, onEvent }: LiveOptions): boolean {
    const shared = useLiveShared();
    const socket = useSocket(shared?.broadcast);
    const latest = useRef({ props, onEvent });
    latest.current = { props, onEvent };
    const names = [...channels].sort().join('\n');
    const healthy = useSocketHealth(socket, names === '' ? [] : names.split('\n'));
    const active = shared !== null && names !== '';

    useEffect(() => {
        if (!socket || names === '') return;
        const receive = ((event: LiveEvent) => {
            latest.current.onEvent?.(event);
            queueReload(latest.current.props(event));
        }) as never;
        const stops = names.split('\n').map((name) => socket.listen(name, { [LIVE_EVENT]: receive }));
        const stopReconnects = socket.onReconnect(() => queueReload(latest.current.props(null)));
        return () => {
            for (const stop of stops) stop();
            stopReconnects();
        };
    }, [socket, names]);

    const interval = shared?.pollInterval ?? null;
    useEffect(() => {
        if (!active || !shouldPoll(interval, healthy)) return;
        const timer = window.setInterval(() => queueReload(latest.current.props(null)), interval ?? 0);
        return () => window.clearInterval(timer);
    }, [active, interval, healthy]);

    return active && healthy;
}

const MARK_LIFETIME = 2600;

export function useLiveMarks(): [ReadonlySet<string>, (key: string) => void] {
    const [marks, setMarks] = useState<ReadonlySet<string>>(() => new Set());
    const timers = useRef(new Map<string, number>());

    useEffect(() => {
        const running = timers.current;
        return () => {
            for (const timer of running.values()) window.clearTimeout(timer);
        };
    }, []);

    const mark = useCallback((key: string) => {
        window.clearTimeout(timers.current.get(key));
        setMarks((current) => new Set(current).add(key));
        timers.current.set(
            key,
            window.setTimeout(() => {
                timers.current.delete(key);
                setMarks((current) => {
                    const next = new Set(current);
                    next.delete(key);
                    return next;
                });
            }, MARK_LIFETIME),
        );
    }, []);

    return [marks, mark];
}
