import type { AdminNotification } from '@laravel-admin/core';
import { XIcon } from 'lucide-react';
import { toast } from 'sonner';
import NotificationCard from './NotificationCard';
import { t } from '@laravel-admin/core';

/**
 * Shows a notification as a toast. A fixed `id` replaces the toast of the same id instead of stacking
 * it, so a re-rendered page never shows its flash twice.
 */
export function showNotification(notification: AdminNotification, id?: string) {
    toast.custom(
        (toastId) => (
            <div className="relative flex w-[22rem] max-w-[calc(100vw-2rem)] rounded-lg border bg-popover p-3 pe-9 text-popover-foreground shadow-lg">
                <NotificationCard notification={notification} onAction={() => toast.dismiss(toastId)} />
                <button
                    type="button"
                    aria-label={t('notifications.dismiss')}
                    onClick={() => toast.dismiss(toastId)}
                    className="absolute top-2 end-2 rounded-sm p-1 text-muted-foreground transition-colors outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50"
                >
                    <XIcon className="size-4" aria-hidden />
                </button>
            </div>
        ),
        { id, duration: notification.persistent ? Infinity : notification.duration },
    );
}
