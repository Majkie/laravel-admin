import { useHttp } from '@inertiajs/react';
import {
    applyDeleted,
    applyRead,
    ephemeral,
    isNew,
    mergeCreated,
    shouldPoll,
    type NotificationsPage,
    type NotificationsShared,
    type StoredNotification,
} from '@laravel-admin/core';
import { useCallback, useEffect, useRef, useState } from 'react';
import { showNotification } from './toast';
import useNotificationSocket from './useNotificationSocket';

type Empty = Record<string, never>;

export interface Notifications {
    items: StoredNotification[];
    unread: number;
    hasMore: boolean;
    status: 'idle' | 'loading' | 'error';
    /** Loads the newest page, replacing the list. */
    load: () => Promise<void>;
    loadMore: () => Promise<void>;
    markRead: (id: number) => Promise<void>;
    markAllRead: () => Promise<void>;
    remove: (id: number) => Promise<void>;
    clear: () => Promise<void>;
}

/**
 * The inbox behind the bell. Reads and writes go through Inertia's `useHttp`, so they carry the CSRF
 * token and headers of the page. The unread count starts from the shared prop and follows every answer;
 * with `pollInterval` the newest page is fetched while the tab is visible.
 */
export default function useNotifications(shared: NotificationsShared, open: boolean): Notifications {
    const reader = useHttp<Empty, NotificationsPage>();
    const writer = useHttp<Empty, { unread: number }>();
    const [items, setItems] = useState<StoredNotification[]>([]);
    const [unread, setUnread] = useState(shared.unread);
    const [hasMore, setHasMore] = useState(false);
    const [status, setStatus] = useState<Notifications['status']>('idle');
    const openRef = useRef(open);
    openRef.current = open;
    const itemsRef = useRef(items);
    itemsRef.current = items;
    const seen = useRef(new Set<number>());

    // A page visit brings a fresh count.
    useEffect(() => setUnread(shared.unread), [shared.unread]);

    const fetchPage = useCallback(
        async (before?: number) => {
            const query = before === undefined ? '' : `?before=${before}`;
            return reader.get(`${shared.url}${query}`);
        },
        // `reader` changes identity on each render; only the endpoint matters.
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [shared.url],
    );

    const load = useCallback(async () => {
        setStatus('loading');
        try {
            const page = await fetchPage();
            setItems(page.data);
            setHasMore(page.hasMore);
            setUnread(page.unread);
            setStatus('idle');
        } catch {
            setStatus('error');
        }
    }, [fetchPage]);

    const loadMore = useCallback(async () => {
        const last = items.at(-1);
        if (!last) return;
        setStatus('loading');
        try {
            const page = await fetchPage(last.id);
            setItems((current) => [...current, ...page.data.filter((item) => !current.some((c) => c.id === item.id))]);
            setHasMore(page.hasMore);
            setUnread(page.unread);
            setStatus('idle');
        } catch {
            setStatus('error');
        }
    }, [fetchPage, items]);

    const refresh = useCallback(
        () =>
            fetchPage()
                .then((page) => {
                    setUnread(page.unread);
                    if (openRef.current) {
                        setItems(page.data);
                        setHasMore(page.hasMore);
                    }
                })
                .catch(() => undefined),
        [fetchPage],
    );

    const socketHealthy = useNotificationSocket(shared.broadcast, {
        onCreated: (notification) => {
            if (!isNew(seen.current, itemsRef.current, notification.id)) return;
            setItems((current) => mergeCreated(current, notification));
            setUnread((count) => count + 1);
            showNotification(notification, `notification-${notification.id}`);
        },
        onBroadcast: (notification) => showNotification(ephemeral(notification)),
        onRead: (id, count) => {
            setItems((current) => applyRead(current, id, new Date().toISOString()));
            setUnread(count);
        },
        onDeleted: (id, count) => {
            setItems((current) => applyDeleted(current, id));
            if (id === null) setHasMore(false);
            setUnread(count);
        },
        onReconnected: () => void refresh(),
    });

    // Poll the newest page: it carries the count, and refreshes the list while the bell is open.
    useEffect(() => {
        if (!shouldPoll(shared.pollInterval, socketHealthy)) return;
        const timer = window.setInterval(() => {
            if (document.visibilityState !== 'visible') return;
            void refresh();
        }, shared.pollInterval ?? 0);
        return () => window.clearInterval(timer);
    }, [shared.pollInterval, socketHealthy, refresh]);

    /** Applies `change` to the list at once, sends `request`, and reloads the list when it fails. */
    const write = useCallback(
        async (change: () => void, request: () => Promise<{ unread: number }>) => {
            change();
            try {
                setUnread((await request()).unread);
            } catch {
                await load();
            }
        },
        [load],
    );

    const readAt = () => new Date().toISOString();

    return {
        items,
        unread,
        hasMore,
        status,
        load,
        loadMore,
        markRead: (id) =>
            write(
                () => {
                    const target = items.find((item) => item.id === id);
                    if (!target || target.readAt) return;
                    setItems((current) =>
                        current.map((item) => (item.id === id ? { ...item, readAt: readAt() } : item)),
                    );
                    setUnread((count) => Math.max(0, count - 1));
                },
                () => writer.post(`${shared.url}/${id}/read`),
            ),
        markAllRead: () =>
            write(
                () => {
                    setItems((current) => current.map((item) => ({ ...item, readAt: item.readAt ?? readAt() })));
                    setUnread(0);
                },
                () => writer.post(`${shared.url}/read`),
            ),
        remove: (id) =>
            write(
                () => {
                    const target = items.find((item) => item.id === id);
                    setItems((current) => current.filter((item) => item.id !== id));
                    if (target && !target.readAt) setUnread((count) => Math.max(0, count - 1));
                },
                () => writer.delete(`${shared.url}/${id}`),
            ),
        clear: () =>
            write(
                () => {
                    setItems([]);
                    setHasMore(false);
                    setUnread(0);
                },
                () => writer.delete(shared.url),
            ),
    };
}
