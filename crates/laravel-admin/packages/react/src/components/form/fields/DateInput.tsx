import { localInputToUtc, t, utcToLocalInput } from '@laravel-admin/core';
import { useId } from 'react';
import { useTimezone } from '../../../hooks/useTimezone';
import type { FieldComponentProps } from '../../../registries';
import { DatePicker, formatIsoDate } from '../../ui/date-picker';
import { Input } from '../../ui/input';
import FieldWrapper, { describedBy } from './FieldWrapper';

/** The value of a date-time as a `datetime-local` input shows it: `2026-12-02T10:30`, in UTC. */
export function toLocalInput(value: unknown, seconds = false): string {
    if (typeof value !== 'string') return '';
    const match = /^(\d{4}-\d{2}-\d{2})[T ](\d{2}:\d{2})(:\d{2})?/.exec(value);
    if (!match) return '';
    return `${match[1]}T${match[2]}${seconds && match[3] ? match[3] : ''}`;
}

/** The value a `datetime-local` input holds as the RFC 3339 UTC text the server decodes. */
export function fromLocalInput(text: string): string {
    if (text === '') return '';
    return `${text}${/T\d{2}:\d{2}$/.test(text) ? ':00' : ''}Z`;
}

function timeInput(value: unknown, seconds: boolean): string {
    if (typeof value !== 'string') return '';
    const match = /^(\d{2}:\d{2})(:\d{2})?/.exec(value);
    return match ? `${match[1]}${seconds && match[2] ? match[2] : ''}` : '';
}

function dateInput(value: unknown): string {
    return typeof value === 'string' && /^\d{4}-\d{2}-\d{2}/.test(value) ? value.slice(0, 10) : '';
}

/** A date, date-time (stored in UTC, shown in the field's, the panel's or the browser's zone) or time picker. */
export default function DateInput({ field, value, error, onChange, onBlur, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const timezone = useTimezone(field.props.timezone);
    const seconds = field.props.seconds === true;
    const kind = field.type;
    const local = kind === 'datetime' ? utcToLocalInput(value, timezone, seconds) : '';
    const bound = (side: unknown) =>
        typeof side === 'string'
            ? kind === 'datetime'
                ? utcToLocalInput(side, timezone).slice(0, 10)
                : side.slice(0, kind === 'time' ? 8 : 10)
            : undefined;
    const aria = {
        'aria-invalid': error ? true : undefined,
        'aria-describedby': describedBy(id, error, field.helperText),
    };

    function timeField(text: string, change: (time: string) => void, timeId = id) {
        return (
            <Input
                id={timeId}
                name={kind === 'time' ? field.name : undefined}
                type="time"
                value={text}
                min={kind === 'time' ? bound(field.props.min) : undefined}
                max={kind === 'time' ? bound(field.props.max) : undefined}
                step={seconds ? 1 : undefined}
                required={field.required}
                disabled={disabled}
                {...aria}
                aria-label={kind === 'datetime' ? t('form.time', {}, 'Time') : undefined}
                className="w-auto min-w-32 appearance-none bg-background [&::-webkit-calendar-picker-indicator]:hidden [&::-webkit-calendar-picker-indicator]:appearance-none"
                onChange={(event) => change(event.target.value)}
                onBlur={onBlur}
            />
        );
    }

    let control;
    if (kind === 'time') {
        control = timeField(timeInput(value, seconds), onChange);
    } else if (kind === 'datetime') {
        const [day = '', time = ''] = local.split('T');
        const emit = (nextDay: string, nextTime: string) =>
            onChange(nextDay === '' ? '' : localInputToUtc(`${nextDay}T${nextTime || '00:00'}`, timezone));
        control = (
            <div className="flex flex-wrap gap-2">
                <DatePicker
                    id={id}
                    value={day}
                    min={bound(field.props.min)}
                    max={bound(field.props.max)}
                    disabled={disabled}
                    invalid={Boolean(error)}
                    aria-describedby={aria['aria-describedby']}
                    onChange={(nextDay) => emit(nextDay, time)}
                    onBlur={onBlur}
                />
                {timeField(time, (nextTime) => emit(day || todayIso(), nextTime), `${id}-time`)}
            </div>
        );
    } else {
        control = (
            <DatePicker
                id={id}
                value={dateInput(value)}
                min={bound(field.props.min)}
                max={bound(field.props.max)}
                disabled={disabled}
                invalid={Boolean(error)}
                aria-describedby={aria['aria-describedby']}
                onChange={onChange}
                onBlur={onBlur}
            />
        );
    }

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={error}
            pending={pending}
        >
            {control}
        </FieldWrapper>
    );
}

function todayIso(): string {
    return formatIsoDate(new Date());
}
