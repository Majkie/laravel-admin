import type { TableFilter } from '@laravel-admin/core';
import { activeDirection, dateRangeLabel, formatDateRange, parseDateRange, t } from '@laravel-admin/core';
import { CalendarRange, X } from 'lucide-react';
import { useState } from 'react';
import { cn } from '../../lib/utils';
import Button from '../Button';
import { Calendar } from '../ui/calendar';
import { calendarFormatters, displayDate, formatIsoDate, parseIsoDate } from '../ui/date-picker';
import { Popover, PopoverContent, PopoverTrigger } from '../ui/popover';

interface DateRangeFilterProps {
    filter: TableFilter;
    onChange: (value: string | null) => void;
}

/** A button that opens preset shortcuts and a custom from/to range of days. */
export default function DateRangeFilter({ filter, onChange }: DateRangeFilterProps) {
    const presets = filter.config?.presets ?? [];
    const range = parseDateRange(filter.value, presets);
    const label = dateRangeLabel(filter.value, presets);
    const [open, setOpen] = useState(false);
    const [from, setFrom] = useState(range.from);
    const [to, setTo] = useState(range.to);

    function choose(value: string | null) {
        onChange(value);
        setOpen(false);
    }

    const custom = formatDateRange(from, to);
    const fromDate = parseIsoDate(from);
    const toDate = parseIsoDate(to);
    const selected = fromDate ? { from: fromDate, to: toDate } : undefined;

    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                setOpen(next);
                if (next) {
                    setFrom(range.from);
                    setTo(range.to);
                }
            }}
        >
            <PopoverTrigger asChild>
                <Button
                    variant="secondary"
                    aria-label={label ? `${filter.label}: ${label}` : filter.label}
                    className={cn(
                        'bg-card',
                        label === null ? 'font-normal text-muted-foreground' : 'border-foreground/30 font-medium',
                    )}
                >
                    <CalendarRange aria-hidden />
                    {label ?? filter.label}
                </Button>
            </PopoverTrigger>
            <PopoverContent align="start" className="flex w-auto max-w-[calc(100vw-2rem)] flex-col gap-3 p-3">
                <fieldset className="flex flex-col gap-1">
                    <legend className="mb-1 text-xs font-medium text-muted-foreground">{filter.label}</legend>
                    <div className="grid grid-cols-2 gap-1">
                        {presets.map((preset) => (
                            <button
                                key={preset.value}
                                type="button"
                                aria-pressed={range.preset === preset.value}
                                onClick={() => choose(preset.value)}
                                className={cn(
                                    'rounded-md border px-2.5 py-1.5 text-start text-sm transition-colors hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none',
                                    range.preset === preset.value && 'border-foreground/30 bg-accent font-medium',
                                )}
                            >
                                {preset.label}
                            </button>
                        ))}
                    </div>
                </fieldset>
                <form
                    className="flex flex-col gap-2 border-t pt-3"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (custom !== null) choose(custom);
                    }}
                >
                    <p className="text-xs font-medium text-muted-foreground">{t('table.custom_range')}</p>
                    <Calendar
                        mode="range"
                        className="mx-auto p-0"
                        selected={selected}
                        defaultMonth={selected?.from}
                        dir={activeDirection()}
                        formatters={calendarFormatters()}
                        onSelect={(next) => {
                            setFrom(next?.from ? formatIsoDate(next.from) : '');
                            setTo(next?.to ? formatIsoDate(next.to) : '');
                        }}
                    />
                    <p className="text-center text-xs text-muted-foreground" aria-live="polite">
                        {fromDate ? displayDate(fromDate) : t('table.from')} –{' '}
                        {toDate ? displayDate(toDate) : t('table.to')}
                    </p>
                    <div className="flex items-center justify-between gap-2">
                        {label !== null ? (
                            <Button variant="ghost" onClick={() => choose(null)} className="text-muted-foreground">
                                <X aria-hidden /> {t('table.clear')}
                            </Button>
                        ) : (
                            <span />
                        )}
                        <Button type="submit" disabled={custom === null}>
                            {t('common.apply')}
                        </Button>
                    </div>
                </form>
            </PopoverContent>
        </Popover>
    );
}
