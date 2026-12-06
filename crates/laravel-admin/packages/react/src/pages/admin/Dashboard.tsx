import { Link } from '@inertiajs/react';
import type { DashboardProps } from '@laravel-admin/core';
import { useCallback, useMemo } from 'react';
import { LiveDot } from '../../components/live/presence';
import { useLiveReload, useLiveShared } from '../../components/live/useLive';
import PageHeader from '../../components/shell/PageHeader';
import DashboardWidgets from '../../components/widgets/DashboardWidgets';
import { formatNumber, t } from '@laravel-admin/core';

export default function Dashboard({ title, resources, widgetSlots = [], dashboardFilters = [] }: DashboardProps) {
    const shared = useLiveShared();
    const channels = useMemo(() => Object.values(shared?.channels ?? {}), [shared?.channels]);
    const slots = widgetSlots.map((slot) => slot.prop).join('\n');
    const props = useCallback(() => ['resources', ...(slots === '' ? [] : slots.split('\n'))], [slots]);
    const connected = useLiveReload({ channels, props });

    return (
        <>
            <PageHeader title={title} actions={<LiveDot connected={connected} />} />
            <DashboardWidgets slots={widgetSlots} filters={dashboardFilters} />
            {resources.length === 0 ? (
                <p className="rounded-xl border border-dashed border-admin-border-strong p-8 text-center text-sm text-admin-text-muted">
                    {t('resource.none_registered')}
                </p>
            ) : (
                <ul className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                    {resources.map((resource) => (
                        <li key={resource.url}>
                            <Link
                                href={resource.url}
                                className="group flex h-full flex-col gap-1 rounded-xl border border-admin-border bg-admin-surface p-4 shadow-admin transition-colors hover:border-admin-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-admin-ring"
                            >
                                <span className="text-sm font-medium text-admin-text-muted group-hover:text-admin-accent">
                                    {resource.label}
                                </span>
                                <span className="text-3xl font-semibold tracking-tight tabular-nums">
                                    {formatNumber(resource.count)}
                                </span>
                            </Link>
                        </li>
                    ))}
                </ul>
            )}
        </>
    );
}
