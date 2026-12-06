import { intlLocale } from '@laravel-admin/core';
const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ['year', 365 * 24 * 3600],
    ['month', 30 * 24 * 3600],
    ['week', 7 * 24 * 3600],
    ['day', 24 * 3600],
    ['hour', 3600],
    ['minute', 60],
];

/** "5 minutes ago" for an ISO timestamp; "now" below a minute. */
export function timeAgo(iso: string, now = Date.now()): string {
    const seconds = Math.round((new Date(iso).getTime() - now) / 1000);
    if (Number.isNaN(seconds)) return '';
    const format = new Intl.RelativeTimeFormat(intlLocale(), { numeric: 'auto' });
    const [unit, size] = units.find(([, size]) => Math.abs(seconds) >= size) ?? ['second', 1];
    return unit === 'second' ? format.format(0, 'second') : format.format(Math.trunc(seconds / size), unit);
}
