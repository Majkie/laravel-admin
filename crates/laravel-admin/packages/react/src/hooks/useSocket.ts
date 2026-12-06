import type { LiveBroadcast } from '@laravel-admin/core';
import { useCallback, useEffect, useState, useSyncExternalStore } from 'react';
import { openSocket, type Socket } from '../lib/socket';

export function useSocket(config: LiveBroadcast | null | undefined): Socket | null {
    const [socket, setSocket] = useState<Socket | null>(null);
    const { key, endpoint, authEndpoint } = config ?? {};

    useEffect(() => {
        if (!key || !endpoint || !authEndpoint) return;
        const opened = openSocket({ key, endpoint, authEndpoint });
        setSocket(opened);
        return () => {
            opened.release();
            setSocket(null);
        };
    }, [key, endpoint, authEndpoint]);

    return socket;
}

const never = () => () => {};

export function useSocketHealth(socket: Socket | null, channels: readonly string[]): boolean {
    const names = channels.join('\n');
    const read = useCallback(
        () => socket !== null && socket.healthy(names === '' ? [] : names.split('\n')),
        [socket, names],
    );
    return useSyncExternalStore(socket?.subscribe ?? never, read, () => false);
}
