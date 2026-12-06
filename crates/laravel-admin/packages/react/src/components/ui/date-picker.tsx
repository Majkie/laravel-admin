import * as React from 'react';
import { activeDirection, intlLocale, t } from '@laravel-admin/core';
import { CalendarIcon } from 'lucide-react';
import type { DateRange, Formatters, Matcher } from 'react-day-picker';
import { cn } from '../../lib/utils';
import { Button } from './button';
import { Calendar } from './calendar';
import { Popover, PopoverContent, PopoverTrigger } from './popover';

/** `YYYY-MM-DD` as a local-midnight `Date`, or undefined when it is not one. */
export function parseIsoDate(text: string | undefined | null): Date | undefined {
    const match = typeof text === 'string' ? /^(\d{4})-(\d{2})-(\d{2})/.exec(text) : null;
    if (!match) return undefined;
    const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
    return Number.isNaN(date.getTime()) ? undefined : date;
}

export function formatIsoDate(date: Date): string {
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export function displayDate(date: Date): string {
    return date.toLocaleDateString(intlLocale(), { dateStyle: 'medium' });
}

/** Month, weekday and caption names in the panel's language rather than react-day-picker's English. */
export function calendarFormatters(): Partial<Formatters> {
    const locale = intlLocale();
    return {
        formatCaption: (month) => month.toLocaleDateString(locale, { month: 'long', year: 'numeric' }),
        formatMonthDropdown: (month) => month.toLocaleDateString(locale, { month: 'short' }),
        formatWeekdayName: (day) => day.toLocaleDateString(locale, { weekday: 'short' }).slice(0, 2),
    };
}

/** The days outside `min`..`max`, both `YYYY-MM-DD`. */
export function boundsMatcher(min?: string, max?: string): Matcher[] {
    const before = parseIsoDate(min);
    const after = parseIsoDate(max);
    return [...(before ? [{ before }] : []), ...(after ? [{ after }] : [])];
}

function yearsFromNow(years: number): Date {
    return new Date(new Date().getFullYear() + years, years < 0 ? 0 : 11);
}

interface DatePickerProps {
    id?: string;
    value: string;
    onChange: (value: string) => void;
    onBlur?: () => void;
    min?: string;
    max?: string;
    placeholder?: string;
    disabled?: boolean;
    invalid?: boolean;
    className?: string;
    'aria-describedby'?: string;
    'aria-label'?: string;
}

/** A button that opens a calendar; holds and reports the day as `YYYY-MM-DD`. */
function DatePicker({
    id,
    value,
    onChange,
    onBlur,
    min,
    max,
    placeholder,
    disabled,
    invalid,
    className,
    ...aria
}: DatePickerProps) {
    const [open, setOpen] = React.useState(false);
    const selected = parseIsoDate(value);

    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                setOpen(next);
                if (!next) onBlur?.();
            }}
        >
            <PopoverTrigger asChild>
                <Button
                    id={id}
                    type="button"
                    variant="outline"
                    disabled={disabled}
                    aria-invalid={invalid ? true : undefined}
                    data-empty={!selected}
                    className={cn(
                        'w-auto min-w-48 justify-start text-start font-normal data-[empty=true]:text-muted-foreground',
                        className,
                    )}
                    {...aria}
                >
                    <CalendarIcon aria-hidden />
                    {selected ? displayDate(selected) : (placeholder ?? t('form.pick_date', {}, 'Pick a date'))}
                </Button>
            </PopoverTrigger>
            <PopoverContent className="w-auto overflow-hidden p-0" align="start">
                <Calendar
                    mode="single"
                    selected={selected}
                    defaultMonth={selected}
                    captionLayout="dropdown"
                    startMonth={parseIsoDate(min) ?? yearsFromNow(-100)}
                    endMonth={parseIsoDate(max) ?? yearsFromNow(50)}
                    dir={activeDirection()}
                    formatters={calendarFormatters()}
                    disabled={boundsMatcher(min, max)}
                    onSelect={(date) => {
                        onChange(date ? formatIsoDate(date) : '');
                        setOpen(false);
                        onBlur?.();
                    }}
                />
            </PopoverContent>
        </Popover>
    );
}

export type { DateRange };
export { DatePicker };
