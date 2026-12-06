import { Deferred, usePage } from '@inertiajs/react';
import { t, type Widget, widgetSpans } from '@laravel-admin/core';
import type { CSSProperties, ReactNode } from 'react';
import { WidgetsPropContext } from './context';
import { useWidgetPolling } from './reload';
import { widgets as registry } from '../../registries';

export const spanClass = 'col-span-12 sm:col-span-(--span-sm) md:col-span-(--span-md) lg:col-span-(--span)';

/** The CSS variables `spanClass` reads: columns of the 12-column grid at each breakpoint. */
export function spanStyle(spans: Parameters<typeof widgetSpans>[0]): CSSProperties {
    const { sm, md, lg } = widgetSpans(spans);
    return { '--span-sm': sm, '--span-md': md, '--span': lg } as CSSProperties;
}

function Unknown({ type }: { type: string }) {
    return (
        <p className="rounded-xl border border-dashed border-admin-border-strong p-5 text-sm text-admin-text-muted">
            No widget is registered for the type &ldquo;{type}&rdquo;.
        </p>
    );
}

/** One widget rendered with the component registered for its type, polling when it asks to. */
export function WidgetView({ widget }: { widget: Widget }) {
    useWidgetPolling(widget.poll);
    const Component = registry.has(widget.type) ? registry.get(widget.type) : null;
    return Component ? <Component widget={widget} /> : <Unknown type={widget.type} />;
}

/**
 * Lays widgets out on a 12-column grid, rendering each with the component registered for its type.
 * `prop` names the Inertia prop that holds them, for widgets that reload it (table widgets).
 */
export default function Widgets({ widgets, prop = 'widgets' }: { widgets: Widget[]; prop?: string }) {
    if (widgets.length === 0) return null;

    return (
        <WidgetsPropContext value={prop}>
            <div className="grid grid-cols-12 gap-4">
                {widgets.map((widget) => (
                    <div
                        key={`${widget.type}:${widget.name}`}
                        className={`min-w-0 ${spanClass}`}
                        style={spanStyle(widget)}
                    >
                        <WidgetView widget={widget} />
                    </div>
                ))}
            </div>
        </WidgetsPropContext>
    );
}

/** Placeholder cards that stand in for widgets while they load. */
export function WidgetsSkeleton() {
    const card = 'rounded-xl border border-admin-border bg-admin-surface shadow-admin';
    return (
        <div role="status" aria-busy="true" className="grid grid-cols-12 gap-4 motion-safe:animate-pulse">
            <span className="sr-only">{t('widgets.loading_all')}</span>
            {[0, 1, 2, 3].map((index) => (
                <div key={index} className={`${card} col-span-12 h-32 sm:col-span-6 lg:col-span-3`} />
            ))}
            <div className={`${card} col-span-12 h-72 lg:col-span-6`} />
            <div className={`${card} col-span-12 h-72 lg:col-span-6`} />
        </div>
    );
}

interface DeferredWidgetsProps {
    /** Name of the deferred prop, `widgets` unless the handler used another. */
    data?: string;
    /** The prop's value: undefined until the client has fetched it. */
    widgets?: Widget[];
    fallback?: ReactNode;
    className?: string;
}

/**
 * `Widgets` for a deferred prop: shows a skeleton until the server has sent the widgets, and renders
 * nothing when the page has no such prop (for example a resource without header widgets).
 */
export function DeferredWidgets({ data = 'widgets', widgets, fallback, className }: DeferredWidgetsProps) {
    const { deferredProps, initialDeferredProps } = usePage();
    const pending = [deferredProps, initialDeferredProps].some((groups) =>
        Object.values(groups ?? {}).some((props) => [props].flat().includes(data)),
    );
    if (widgets === undefined && !pending) return null;

    return (
        <div className={className}>
            <Deferred data={data} fallback={fallback ?? <WidgetsSkeleton />}>
                <Widgets widgets={widgets ?? []} prop={data} />
            </Deferred>
        </div>
    );
}
