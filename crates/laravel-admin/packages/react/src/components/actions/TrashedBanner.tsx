import { router } from '@inertiajs/react';
import type { TrashedState } from '@laravel-admin/core';
import { ArchiveRestore, Trash2 } from 'lucide-react';
import { useState } from 'react';
import {
    AlertDialog,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    AlertDialogTrigger,
} from '../ui/alert-dialog';
import { Button } from '../ui/button';
import { formatLocalDate, t } from '@laravel-admin/core';

function post(trashed: TrashedState, action: string, extra: Record<string, unknown>, onFinish: () => void) {
    router.post(
        `${trashed.actionsUrl.replace(/\/$/, '')}/${action}`,
        { keys: [trashed.key], ...extra },
        {
            preserveScroll: true,
            onFinish,
        },
    );
}

export default function TrashedBanner({ trashed, label }: { trashed: TrashedState; label: string }) {
    const [processing, setProcessing] = useState(false);
    const [open, setOpen] = useState(false);
    const run = (action: string, extra: Record<string, unknown> = {}) => {
        setProcessing(true);
        post(trashed, action, extra, () => setProcessing(false));
    };

    return (
        <div
            role="status"
            className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-950 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-100"
        >
            <p>
                {trashed.deletedAt
                    ? t('trash.in_trash_since', {
                          label,
                          date: formatLocalDate(trashed.deletedAt, { dateStyle: 'medium', timeStyle: 'short' }),
                      })
                    : t('trash.in_trash', { label })}{' '}
                {t('trash.read_only')}
            </p>
            <div className="flex items-center gap-2">
                {trashed.canRestore && (
                    <Button variant="secondary" size="sm" disabled={processing} onClick={() => run('restore')}>
                        <ArchiveRestore /> {t('trash.restore')}
                    </Button>
                )}
                {trashed.canForceDelete && (
                    <AlertDialog open={open} onOpenChange={(next) => !processing && setOpen(next)}>
                        <AlertDialogTrigger asChild>
                            <Button
                                variant="ghost"
                                size="sm"
                                className="text-destructive hover:bg-destructive/10 hover:text-destructive"
                            >
                                <Trash2 /> {t('trash.delete_permanently')}
                            </Button>
                        </AlertDialogTrigger>
                        <AlertDialogContent>
                            <AlertDialogHeader>
                                <AlertDialogTitle>{t('trash.permanent_title', { label })}</AlertDialogTitle>
                                <AlertDialogDescription>{t('delete.description')}</AlertDialogDescription>
                            </AlertDialogHeader>
                            <AlertDialogFooter>
                                <AlertDialogCancel disabled={processing}>
                                    {t('delete.keep', { label })}
                                </AlertDialogCancel>
                                <Button
                                    variant="destructive"
                                    disabled={processing}
                                    // `then` names where to go afterwards; the object is never awaited.
                                    // eslint-disable-next-line unicorn/no-thenable
                                    onClick={() => run('force_delete', { then: 'index' })}
                                >
                                    {processing ? t('common.deleting') : t('trash.permanent_confirm', { label })}
                                </Button>
                            </AlertDialogFooter>
                        </AlertDialogContent>
                    </AlertDialog>
                )}
            </div>
        </div>
    );
}
