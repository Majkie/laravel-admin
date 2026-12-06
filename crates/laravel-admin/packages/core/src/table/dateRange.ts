import { t } from '../i18n';
import type { DatePreset } from '../types';

export interface DateRangeValue {
    preset: string | null;
    from: string;
    to: string;
}

const DAY = /^\d{4}-\d{2}-\d{2}$/;

/** Reads a date range filter value: a preset slug, or `from..to` with either side empty. */
export function parseDateRange(value: string | null, presets: DatePreset[]): DateRangeValue {
    if (value === null || value === '') return { preset: null, from: '', to: '' };
    if (presets.some((preset) => preset.value === value)) return { preset: value, from: '', to: '' };
    const [from = '', to = ''] = value.split('..');
    return { preset: null, from: DAY.test(from) ? from : '', to: DAY.test(to) ? to : '' };
}

/** The query value for a custom range; null when neither day is set. */
export function formatDateRange(from: string, to: string): string | null {
    if (!DAY.test(from) && !DAY.test(to)) return null;
    return `${DAY.test(from) ? from : ''}..${DAY.test(to) ? to : ''}`;
}

/** Text for the filter button: the preset's label, or the days of the range. */
export function dateRangeLabel(value: string | null, presets: DatePreset[]): string | null {
    const range = parseDateRange(value, presets);
    if (range.preset !== null) return presets.find((preset) => preset.value === range.preset)?.label ?? null;
    if (range.from && range.to)
        return range.from === range.to
            ? range.from
            : t('table.date_range', { from: range.from, to: range.to }, '{from} to {to}');
    if (range.from) return t('table.date_from', { date: range.from }, 'From {date}');
    if (range.to) return t('table.date_until', { date: range.to }, 'Until {date}');
    return null;
}
