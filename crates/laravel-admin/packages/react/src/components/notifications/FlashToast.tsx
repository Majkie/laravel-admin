import { usePage } from '@inertiajs/react';
import type { AdminNotification } from '@laravel-admin/core';
import { useEffect } from 'react';
import { toast } from 'sonner';
import { trackImport } from './importProgress';
import { showNotification } from './toast';
import { Toaster } from '../ui/sonner';
import { activeDirection } from '@laravel-admin/core';

/**
 * Shows the notifications the server flashed (`flash.notifications`) as toasts, and a plain
 * `flash.toast` string for applications that still flash one. Usable on any page.
 */
export default function FlashToast() {
    const { flash } = usePage();

    useEffect(() => {
        // Fixed ids keep a re-run effect (strict mode) from stacking the same message twice.
        const notifications = flash.notifications;
        if (Array.isArray(notifications)) {
            notifications.forEach((notification: AdminNotification, index) =>
                showNotification(notification, `flash-${index}`),
            );
        }
        const imported = flash.import as { url?: string } | undefined;
        if (imported && typeof imported.url === 'string') trackImport(imported.url);
        const download = flash.download;
        if (typeof download === 'string' && download !== '') {
            const link = document.createElement('a');
            link.href = download;
            link.rel = 'noopener';
            document.body.appendChild(link);
            link.click();
            link.remove();
        }
        const message = flash.toast;
        if (typeof message === 'string' && message !== '') toast(message, { id: 'flash' });
    }, [flash]);

    return <Toaster position={activeDirection() === 'rtl' ? 'bottom-left' : 'bottom-right'} dir={activeDirection()} />;
}
