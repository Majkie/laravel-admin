import type { NotificationsShared, StoredNotification } from '@laravel-admin/core';
import { BellIcon, CheckCheckIcon, CheckIcon, InboxIcon, Trash2Icon, XIcon } from 'lucide-react';
import { useEffect, useState } from 'react';
import { cn } from '../../lib/utils';
import { Button } from '../ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '../ui/popover';
import { Skeleton } from '../ui/skeleton';
import NotificationCard from './NotificationCard';
import { timeAgo } from './time';
import useNotifications from './useNotifications';
import { t } from '@laravel-admin/core';

function NotificationRow({
    notification,
    onRead,
    onRemove,
}: {
    notification: StoredNotification;
    onRead: () => void;
    onRemove: () => void;
}) {
    const unread = notification.readAt === null;
    return (
        <li className={cn('flex gap-2 px-3 py-3', unread && 'bg-accent/40')}>
            <NotificationCard
                notification={notification}
                onAction={(action) => {
                    if (action.markAsRead && unread) onRead();
                }}
                meta={
                    <time
                        dateTime={notification.createdAt}
                        className="shrink-0 text-xs font-normal text-muted-foreground"
                    >
                        {timeAgo(notification.createdAt)}
                    </time>
                }
            />
            <div className="flex shrink-0 flex-col items-center gap-1">
                {unread ? (
                    <Button
                        variant="ghost"
                        size="icon-xs"
                        aria-label={t('notifications.mark_read_named', { title: notification.title })}
                        title={t('notifications.mark_read')}
                        onClick={onRead}
                    >
                        <CheckIcon aria-hidden />
                    </Button>
                ) : null}
                <Button
                    variant="ghost"
                    size="icon-xs"
                    aria-label={t('notifications.delete_named', { title: notification.title })}
                    title={t('common.delete')}
                    onClick={onRemove}
                >
                    <XIcon aria-hidden />
                </Button>
                {unread && <span className="sr-only">{t('notifications.unread')}</span>}
            </div>
        </li>
    );
}

/** The header's bell: the unread count on the button, the inbox in a popover that loads when it opens. */
export default function NotificationBell({ notifications }: { notifications: NotificationsShared }) {
    const [open, setOpen] = useState(false);
    const inbox = useNotifications(notifications, open);
    const { load } = inbox;

    useEffect(() => {
        if (open) void load();
    }, [open, load]);

    const label = inbox.unread > 0 ? t('notifications.bell_unread', { count: inbox.unread }) : t('notifications.bell');
    const firstLoad = inbox.status === 'loading' && inbox.items.length === 0;

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <Button variant="ghost" size="icon-sm" aria-label={label} className="relative text-muted-foreground">
                    <BellIcon aria-hidden />
                    {inbox.unread > 0 && (
                        <span
                            aria-hidden
                            className="absolute -top-0.5 -end-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-primary px-1 text-[0.625rem] leading-none font-semibold text-primary-foreground tabular-nums"
                        >
                            {inbox.unread > 99 ? '99+' : inbox.unread}
                        </span>
                    )}
                </Button>
            </PopoverTrigger>
            <PopoverContent align="end" className="w-[26rem] max-w-[calc(100vw-1.5rem)] p-0">
                <div className="flex items-center justify-between gap-2 border-b px-3 py-2">
                    <h2 className="text-sm font-semibold">{t('notifications.bell')}</h2>
                    <div className="flex items-center gap-1">
                        <Button
                            variant="ghost"
                            size="xs"
                            disabled={inbox.unread === 0}
                            onClick={() => void inbox.markAllRead()}
                        >
                            <CheckCheckIcon aria-hidden />
                            {t('notifications.mark_all_read')}
                        </Button>
                        <Button
                            variant="ghost"
                            size="xs"
                            disabled={inbox.items.length === 0}
                            onClick={() => void inbox.clear()}
                        >
                            <Trash2Icon aria-hidden />
                            {t('notifications.clear_all')}
                        </Button>
                    </div>
                </div>
                <div className="max-h-[min(28rem,70vh)] overflow-y-auto" aria-busy={inbox.status === 'loading'}>
                    {firstLoad ? (
                        <div className="space-y-4 p-3" role="status">
                            <span className="sr-only">{t('notifications.loading')}</span>
                            {[0, 1, 2].map((row) => (
                                <div key={row} className="flex gap-3">
                                    <Skeleton className="size-8 rounded-full" />
                                    <div className="flex-1 space-y-2">
                                        <Skeleton className="h-4 w-2/3" />
                                        <Skeleton className="h-3 w-full" />
                                    </div>
                                </div>
                            ))}
                        </div>
                    ) : inbox.status === 'error' && inbox.items.length === 0 ? (
                        <div className="flex flex-col items-center gap-2 px-3 py-8 text-center text-sm" role="alert">
                            <p className="text-muted-foreground">{t('notifications.load_failed')}</p>
                            <Button variant="outline" size="sm" onClick={() => void load()}>
                                {t('common.try_again')}
                            </Button>
                        </div>
                    ) : inbox.items.length === 0 ? (
                        <div className="flex flex-col items-center gap-2 px-3 py-10 text-center text-sm text-muted-foreground">
                            <InboxIcon className="size-6" aria-hidden />
                            <p>{t('notifications.caught_up')}</p>
                        </div>
                    ) : (
                        <ul className="divide-y">
                            {inbox.items.map((notification) => (
                                <NotificationRow
                                    key={notification.id}
                                    notification={notification}
                                    onRead={() => void inbox.markRead(notification.id)}
                                    onRemove={() => void inbox.remove(notification.id)}
                                />
                            ))}
                        </ul>
                    )}
                    {inbox.hasMore && (
                        <div className="border-t p-2">
                            <Button
                                variant="ghost"
                                size="sm"
                                className="w-full"
                                disabled={inbox.status === 'loading'}
                                onClick={() => void inbox.loadMore()}
                            >
                                {inbox.status === 'loading' ? t('common.loading') : t('notifications.load_more')}
                            </Button>
                        </div>
                    )}
                </div>
            </PopoverContent>
        </Popover>
    );
}
