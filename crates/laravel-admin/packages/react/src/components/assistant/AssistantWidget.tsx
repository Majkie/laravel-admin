import { t } from '@laravel-admin/core';
import type { AssistantWidgetView, Widget } from '@laravel-admin/core';
import { memo, useEffect, useState } from 'react';
import { widgets as registry } from '../../registries';
import { Skeleton } from '../ui/skeleton';

function AssistantWidget({ view }: { view: AssistantWidgetView }) {
    const [widget, setWidget] = useState<Widget | null>(null);
    const [failed, setFailed] = useState(false);

    useEffect(() => {
        const controller = new AbortController();
        setFailed(false);
        fetch(view.url, {
            credentials: 'same-origin',
            signal: controller.signal,
            headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest' },
        })
            .then((response) => {
                if (!response.ok) throw new Error(String(response.status));
                return response.json() as Promise<Widget>;
            })
            .then(({ poll: _poll, ...loaded }) => setWidget(loaded))
            .catch((error: unknown) => {
                if (error instanceof DOMException && error.name === 'AbortError') return;
                setFailed(true);
            });
        return () => controller.abort();
    }, [view.url]);

    if (failed || (widget !== null && !registry.has(widget.type))) {
        return (
            <p className="rounded-lg border bg-background px-3 py-2 text-xs text-muted-foreground">
                {t('ai.widget_failed')}
            </p>
        );
    }

    if (widget === null) {
        return (
            <div
                className="flex flex-col gap-3 rounded-xl border bg-background p-5"
                role="status"
                aria-label={t('common.loading')}
            >
                <Skeleton className="h-4 w-28" />
                <Skeleton className="h-24 w-full" />
            </div>
        );
    }

    const Component = registry.get(widget.type);
    return (
        <section aria-label={view.title ?? widget.name} className="min-w-0">
            <Component widget={widget} />
        </section>
    );
}

export default memo(AssistantWidget);
