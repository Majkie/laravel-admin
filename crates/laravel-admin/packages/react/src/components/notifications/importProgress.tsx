import { toast } from 'sonner';
import { t } from '@laravel-admin/core';

interface ImportStatus {
    status: string;
    total: number;
    processed: number;
    created: number;
    updated: number;
    failed: number;
    failuresUrl: string | null;
    error: string | null;
}

const id = 'import-progress';
const active = new Set<string>();
const queued: ImportStatus = {
    status: 'queued',
    total: 0,
    processed: 0,
    created: 0,
    updated: 0,
    failed: 0,
    failuresUrl: null,
    error: null,
};

function Progress({ state }: { state: ImportStatus }) {
    const percent = state.total > 0 ? Math.min(100, Math.round((state.processed / state.total) * 100)) : 0;
    return (
        <div
            className="w-full min-w-64 rounded-lg border bg-popover p-3 text-sm text-popover-foreground shadow-md"
            role="status"
        >
            <div className="mb-2 font-medium">{t('import.importing')}</div>
            <div
                role="progressbar"
                aria-label={t('import.progress')}
                aria-valuenow={percent}
                aria-valuemin={0}
                aria-valuemax={100}
                className="h-2 overflow-hidden rounded-full bg-muted"
            >
                <div className="h-full bg-brand transition-all" style={{ width: `${percent}%` }} />
            </div>
            <div className="mt-2 text-xs text-muted-foreground">
                {t('import.counts', {
                    processed: state.processed,
                    total: state.total,
                    saved: state.created + state.updated,
                    failed: state.failed,
                })}
            </div>
        </div>
    );
}

async function fetchStatus(url: string): Promise<ImportStatus | null> {
    const response = await fetch(url, { headers: { Accept: 'application/json' }, credentials: 'same-origin' });
    return response.ok ? ((await response.json()) as ImportStatus) : null;
}

function finish(state: ImportStatus) {
    if (state.status === 'failed') {
        toast.error(t('import.failed'), { id, description: state.error ?? undefined, duration: 10000 });
        return;
    }
    const options = {
        id,
        description: t('import.summary', { created: state.created, updated: state.updated, failed: state.failed }),
        duration: 15000,
        action: state.failuresUrl
            ? { label: t('import.failed_rows'), onClick: () => window.location.assign(state.failuresUrl as string) }
            : undefined,
    };
    if (state.failed > 0) toast.warning(t('import.finished'), options);
    else toast.success(t('import.finished'), options);
}

export function trackImport(url: string) {
    if (active.has(url)) return;
    active.add(url);
    toast.custom(() => <Progress state={queued} />, { id, duration: Infinity });

    const poll = async () => {
        if (document.hidden) {
            document.addEventListener('visibilitychange', poll, { once: true });
            return;
        }
        const state = await fetchStatus(url).catch(() => null);
        if (state === null) {
            active.delete(url);
            toast.dismiss(id);
            return;
        }
        if (state.status === 'completed' || state.status === 'failed') {
            active.delete(url);
            finish(state);
            return;
        }
        toast.custom(() => <Progress state={state} />, { id, duration: Infinity });
        window.setTimeout(poll, 1500);
    };
    void poll();
}
