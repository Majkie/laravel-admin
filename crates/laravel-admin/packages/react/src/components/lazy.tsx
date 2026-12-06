import { lazy, Suspense } from 'react';
import type { ComponentType } from 'react';
import { cn } from '../lib/utils';
import type { FieldComponentProps } from '../registries';
import { Skeleton } from './ui/skeleton';
import { t } from '@laravel-admin/core';

/**
 * Loads a component's code when it first renders, showing `fallback` meanwhile, so a page ships only the
 * fields and widgets it uses.
 */
export function lazyComponent<P extends object>(
    load: () => Promise<{ default: ComponentType<P> }>,
    Fallback: ComponentType<P>,
): ComponentType<P> {
    const Loaded = lazy(load) as ComponentType<P>;

    function LazyComponent(props: P) {
        return (
            <Suspense fallback={<Fallback {...props} />}>
                <Loaded {...props} />
            </Suspense>
        );
    }

    return LazyComponent;
}

const TALL = new Set(['rich-editor', 'markdown-editor']);

/** The label and the box of a field that has not loaded yet, tall for the editors and dropzones. */
export function FieldSkeleton({ field }: FieldComponentProps) {
    const height = TALL.has(field.type) ? 'h-48' : field.type.endsWith('-upload') ? 'h-28' : 'h-9';

    return (
        <div className="flex flex-col gap-2" role="status" aria-busy="true" aria-label={`Loading ${field.label}`}>
            <Skeleton className="h-4 w-28" />
            <Skeleton className={cn('w-full', height)} />
        </div>
    );
}

export function lazyField(load: () => Promise<{ default: ComponentType<FieldComponentProps> }>) {
    return lazyComponent(load, FieldSkeleton);
}

export function WidgetSkeleton() {
    return (
        <div
            className="h-64 animate-pulse rounded-xl border border-admin-border bg-admin-surface"
            role="status"
            aria-label={t('widgets.loading')}
        />
    );
}
