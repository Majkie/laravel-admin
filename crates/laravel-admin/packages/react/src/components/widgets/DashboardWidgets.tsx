import { Deferred, usePage } from '@inertiajs/react';
import { t, type TableFilter, type Widget, type WidgetSlot, widgetUrl } from '@laravel-admin/core';
import { useState } from 'react';
import { cn } from '../../lib/utils';
import DateRangeFilter from '../table/DateRangeFilter';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../ui/select';
import { Skeleton } from '../ui/skeleton';
import { WidgetsPropContext } from './context';
import { visitWidgets } from './reload';
import { DeferredWidgets, spanClass, spanStyle, WidgetView } from './Widgets';

const ALL = '__all__';

function FilterBar({
    filters,
    onChange,
}: {
    filters: TableFilter[];
    onChange: (name: string, value: string | null) => void;
}) {
    return (
        <div role="group" aria-label={t('widgets.dashboard_filters')} className="flex flex-wrap items-center gap-2">
            {filters.map((filter) =>
                filter.type === 'date_range' ? (
                    <DateRangeFilter
                        key={filter.name}
                        filter={filter}
                        onChange={(value) => onChange(filter.name, value)}
                    />
                ) : (
                    <Select
                        key={filter.name}
                        value={filter.value ?? ALL}
                        onValueChange={(value) => onChange(filter.name, value === ALL ? null : value)}
                    >
                        <SelectTrigger
                            aria-label={filter.label}
                            className={cn('bg-card', filter.value === null && 'text-muted-foreground')}
                        >
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent position="popper">
                            <SelectItem value={ALL}>
                                {t('widgets.all_of', { label: filter.label.toLowerCase() })}
                            </SelectItem>
                            {filter.options.map((option) => (
                                <SelectItem key={String(option.value)} value={String(option.value)}>
                                    {option.label}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                ),
            )}
        </div>
    );
}

function SlotSkeleton({ slot }: { slot: WidgetSlot }) {
    return (
        <Skeleton
            role="status"
            aria-busy="true"
            aria-label={t('widgets.loading_named', { name: slot.name.replaceAll('_', ' ') })}
            className="h-64 rounded-xl border border-admin-border bg-admin-surface"
        />
    );
}

function Slot({ slot, value }: { slot: WidgetSlot; value: unknown }) {
    if (slot.columnSpan === null) {
        return (
            <div className="col-span-12 min-w-0">
                <DeferredWidgets data={slot.prop} widgets={value as Widget[] | undefined} />
            </div>
        );
    }

    const widget = value as Widget | undefined;

    return (
        <div className={cn('min-w-0', spanClass)} style={spanStyle(slot)}>
            <Deferred data={slot.prop} fallback={<SlotSkeleton slot={slot} />}>
                {widget ? (
                    <WidgetsPropContext value={slot.prop}>
                        <WidgetView widget={widget} />
                    </WidgetsPropContext>
                ) : null}
            </Deferred>
        </div>
    );
}

/**
 * The dashboard's filter bar and widgets. Every slot is its own deferred prop, so the shell renders at once and
 * each widget appears as its request finishes; changing a filter reloads just those props.
 */
export default function DashboardWidgets({ slots, filters }: { slots: WidgetSlot[]; filters: TableFilter[] }) {
    const { url, props } = usePage();
    const [busy, setBusy] = useState(false);
    const values = props as unknown as Record<string, unknown>;

    if (slots.length === 0 && filters.length === 0) return null;

    const change = (name: string, value: string | null) =>
        visitWidgets(
            widgetUrl(url, { [`filters[${name}]`]: value ?? '' }),
            [...slots.map((slot) => slot.prop), 'dashboardFilters'],
            { onStart: () => setBusy(true), onFinish: () => setBusy(false) },
        );

    return (
        <div className="mb-6 flex flex-col gap-4">
            {filters.length > 0 && <FilterBar filters={filters} onChange={change} />}
            <div aria-busy={busy} className={cn('grid grid-cols-12 gap-4 transition-opacity', busy && 'opacity-60')}>
                {slots.map((slot) => (
                    <Slot key={slot.prop} slot={slot} value={values[slot.prop]} />
                ))}
            </div>
        </div>
    );
}
