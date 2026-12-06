import { Link } from '@inertiajs/react';
import type { AdminNotification, AdminNotificationAction, NotificationStatus } from '@laravel-admin/core';
import { BellIcon, CircleCheckIcon, InfoIcon, OctagonXIcon, TriangleAlertIcon, type LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';
import { Icon, icons } from '../../icons';
import { cn } from '../../lib/utils';
import { buttonVariants } from '../ui/button';
import { t } from '@laravel-admin/core';

const statuses: Record<NotificationStatus, { icon: LucideIcon; tone: string }> = {
    success: { icon: CircleCheckIcon, tone: 'bg-admin-badge-green-bg text-admin-badge-green-fg' },
    info: { icon: InfoIcon, tone: 'bg-admin-badge-blue-bg text-admin-badge-blue-fg' },
    warning: { icon: TriangleAlertIcon, tone: 'bg-admin-badge-yellow-bg text-admin-badge-yellow-fg' },
    danger: { icon: OctagonXIcon, tone: 'bg-admin-badge-red-bg text-admin-badge-red-fg' },
};

const statusLabel = (status: NotificationStatus) =>
    t(status === 'danger' ? 'notifications.error' : `notifications.${status}`);

/** The notification's own icon, or its status's, in a tinted circle. */
export function NotificationIcon({ notification }: { notification: AdminNotification }) {
    const status = notification.status ? statuses[notification.status] : null;
    const Fallback = status?.icon ?? BellIcon;
    return (
        <span
            className={cn(
                'flex size-8 shrink-0 items-center justify-center rounded-full',
                status?.tone ?? 'bg-admin-badge-gray-bg text-admin-badge-gray-fg',
            )}
        >
            {notification.icon && icons.has(notification.icon) ? (
                <Icon name={notification.icon} className="size-4" />
            ) : (
                <Fallback className="size-4" aria-hidden />
            )}
        </span>
    );
}

const isExternal = (url: string) => /^[a-z][a-z0-9+.-]*:/i.test(url) || url.startsWith('//');

interface NotificationActionsProps {
    actions: AdminNotificationAction[];
    /** Called when an action is used, before the browser follows its link. */
    onAction?: (action: AdminNotificationAction) => void;
}

function NotificationActions({ actions, onAction }: NotificationActionsProps) {
    const className = buttonVariants({ variant: 'outline', size: 'xs' });
    return (
        <div className="mt-2 flex flex-wrap gap-2">
            {actions.map((action) =>
                action.newTab || isExternal(action.url) ? (
                    <a
                        key={`${action.label}-${action.url}`}
                        href={action.url}
                        className={className}
                        onClick={() => onAction?.(action)}
                        {...(action.newTab ? { target: '_blank', rel: 'noopener noreferrer' } : {})}
                    >
                        {action.label}
                    </a>
                ) : (
                    <Link
                        key={`${action.label}-${action.url}`}
                        href={action.url}
                        className={className}
                        onClick={() => onAction?.(action)}
                    >
                        {action.label}
                    </Link>
                ),
            )}
        </div>
    );
}

interface NotificationBodyProps {
    notification: AdminNotification;
    onAction?: (action: AdminNotificationAction) => void;
    /** Shown on the title line, such as the time. */
    meta?: ReactNode;
}

/** Icon, title, body and actions of a notification: the content of a toast and of an inbox row. */
export default function NotificationCard({ notification, onAction, meta }: NotificationBodyProps) {
    return (
        <div className="flex min-w-0 flex-1 gap-3">
            <NotificationIcon notification={notification} />
            <div className="min-w-0 flex-1">
                <p className="flex items-baseline justify-between gap-2 text-sm leading-5 font-medium">
                    <span className="min-w-0 break-words">
                        {notification.status && <span className="sr-only">{statusLabel(notification.status)}: </span>}
                        {notification.title}
                    </span>
                    {meta}
                </p>
                {notification.body && (
                    <p className="mt-0.5 text-sm break-words whitespace-pre-line text-muted-foreground">
                        {notification.body}
                    </p>
                )}
                {notification.actions && notification.actions.length > 0 && (
                    <NotificationActions actions={notification.actions} onAction={onAction} />
                )}
            </div>
        </div>
    );
}
