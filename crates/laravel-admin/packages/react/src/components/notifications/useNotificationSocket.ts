import {
    NOTIFICATION_EVENTS,
    type AdminNotification,
    type NotificationsBroadcast,
    type StoredNotification,
} from '@laravel-admin/core';
import { useEffect, useRef } from 'react';
import { useSocket, useSocketHealth } from '../../hooks/useSocket';

export interface SocketHandlers {
    onCreated: (notification: StoredNotification) => void;
    onBroadcast: (notification: AdminNotification) => void;
    onRead: (id: number | null, unread: number) => void;
    onDeleted: (id: number | null, unread: number) => void;
    onReconnected: () => void;
}

export default function useNotificationSocket(
    broadcast: NotificationsBroadcast | null | undefined,
    handlers: SocketHandlers,
): boolean {
    const latest = useRef(handlers);
    latest.current = handlers;
    const channel = broadcast?.channel;
    const socket = useSocket(channel ? broadcast : null);

    useEffect(() => {
        if (!socket || !channel) return;
        const stopListening = socket.listen(channel, {
            [NOTIFICATION_EVENTS.created]: ((payload: { notification: StoredNotification }) =>
                latest.current.onCreated(payload.notification)) as never,
            [NOTIFICATION_EVENTS.broadcast]: ((payload: { notification: AdminNotification }) =>
                latest.current.onBroadcast(payload.notification)) as never,
            [NOTIFICATION_EVENTS.read]: ((payload: { id: number | null; unread: number }) =>
                latest.current.onRead(payload.id, payload.unread)) as never,
            [NOTIFICATION_EVENTS.deleted]: ((payload: { id: number | null; unread: number }) =>
                latest.current.onDeleted(payload.id, payload.unread)) as never,
        });
        const stopReconnects = socket.onReconnect(() => latest.current.onReconnected());
        return () => {
            stopListening();
            stopReconnects();
        };
    }, [socket, channel]);

    return useSocketHealth(socket, channel ? [channel] : []);
}
