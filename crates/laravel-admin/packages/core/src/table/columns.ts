import { intlLocale, t } from '../i18n';
import type { Column, TableData } from '../types';

/** The key a table's column choices are stored under: its actions endpoint, which is the same on every visit. */
export function columnStorageKey(table: Pick<TableData, 'actionsUrl'>): string {
    return `laravel-admin:columns:${table.actionsUrl ?? 'table'}`;
}

/** The names of the columns that start hidden. */
export function defaultHidden(columns: Column[]): string[] {
    return columns.filter((column) => column.hiddenByDefault === true).map((column) => column.name);
}

/** Reads the stored list of hidden column names; null when there is none or it is not a list of text. */
export function parseHidden(raw: string | null): string[] | null {
    if (raw === null) return null;
    try {
        const parsed: unknown = JSON.parse(raw);
        return Array.isArray(parsed) && parsed.every((name) => typeof name === 'string') ? (parsed as string[]) : null;
    } catch {
        return null;
    }
}

/** The columns to show: the user's choice for the toggleable ones, the others always. */
export function visibleColumns(columns: Column[], hidden: string[]): Column[] {
    return columns.filter((column) => column.toggleable !== true || !hidden.includes(column.name));
}

/** `hidden` after the user shows or hides `name`. */
export function toggleHidden(hidden: string[], name: string): string[] {
    return hidden.includes(name) ? hidden.filter((entry) => entry !== name) : [...hidden, name];
}

/** A number as an amount of `currency` (an ISO 4217 code), after dividing by `divideBy`. Null when it is not a number. */
export function formatMoney(value: unknown, currency: string, divideBy = 1): string | null {
    const amount = toNumber(value);
    if (amount === null) return null;
    try {
        return new Intl.NumberFormat(intlLocale(), { style: 'currency', currency }).format(amount / divideBy);
    } catch {
        return `${(amount / divideBy).toFixed(2)} ${currency}`;
    }
}

/** A number with thousands separators and a fixed number of decimals. Null when it is not a number. */
export function formatDecimal(value: unknown, decimals = 0): string | null {
    const amount = toNumber(value);
    if (amount === null) return null;
    return new Intl.NumberFormat(intlLocale(), {
        minimumFractionDigits: decimals,
        maximumFractionDigits: decimals,
    }).format(amount);
}

function toNumber(value: unknown): number | null {
    if (typeof value === 'number') return Number.isFinite(value) ? value : null;
    if (typeof value === 'string' && value.trim() !== '') {
        const parsed = Number(value);
        return Number.isFinite(parsed) ? parsed : null;
    }
    return null;
}

/** The text cut to `limit` characters with an ellipsis, and whether it was cut. */
export function truncateText(text: string, limit: number | null): { text: string; truncated: boolean } {
    if (limit === null || limit < 1) return { text, truncated: false };
    const characters = Array.from(text);
    return characters.length <= limit
        ? { text, truncated: false }
        : { text: `${characters.slice(0, limit).join('').trimEnd()}…`, truncated: true };
}

const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ['year', 365 * 24 * 3600],
    ['month', 30 * 24 * 3600],
    ['week', 7 * 24 * 3600],
    ['day', 24 * 3600],
    ['hour', 3600],
    ['minute', 60],
];

/** "3 hours ago" or "in 2 days" for a time relative to `now`; null when `value` is not a date. */
export function relativeTime(value: unknown, now: number): string | null {
    if (typeof value !== 'string') return null;
    const time = Date.parse(/^\d{4}-\d{2}-\d{2}$/.test(value) ? `${value}T00:00:00Z` : value);
    if (Number.isNaN(time)) return null;
    const seconds = Math.round((time - now) / 1000);
    const formatter = new Intl.RelativeTimeFormat(intlLocale(), { numeric: 'auto' });
    for (const [unit, size] of units) {
        if (Math.abs(seconds) >= size) return formatter.format(Math.trunc(seconds / size), unit);
    }
    return Math.abs(seconds) < 45
        ? t('time.just_now', {}, 'just now')
        : formatter.format(Math.trunc(seconds / 60), 'minute');
}

/** Whether a cell value is true: the server may send booleans, numbers or strings from the database. */
export function isTruthy(value: unknown): boolean {
    return value === true || value === 1 || value === '1' || value === 'true';
}

/** The text `column`'s value shows as, by its `format`; null leaves the value to the default rendering. */
export function formatValue(props: Record<string, unknown>, value: unknown): string | null {
    switch (props.format) {
        case 'money':
            return formatMoney(
                value,
                typeof props.currency === 'string' ? props.currency : 'USD',
                typeof props.divideBy === 'number' ? props.divideBy : 1,
            );
        case 'number':
            return formatDecimal(value, typeof props.decimals === 'number' ? props.decimals : 0);
        default:
            return null;
    }
}
