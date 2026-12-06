import { describe, expect, it } from 'vitest';
import {
    columnStorageKey,
    defaultHidden,
    formatMoney,
    formatValue,
    isTruthy,
    formatDecimal,
    parseHidden,
    relativeTime,
    toggleHidden,
    truncateText,
    visibleColumns,
} from './columns';
import type { Column } from '../types';

const column = (name: string, extra: Partial<Column> = {}): Column => ({
    type: 'text',
    name,
    label: name,
    sortable: false,
    props: {},
    ...extra,
});

describe('column visibility', () => {
    const columns = [
        column('id'),
        column('title', { toggleable: true }),
        column('slug', { toggleable: true, hiddenByDefault: true }),
    ];

    it('starts with the columns that are hidden by default', () => {
        expect(defaultHidden(columns)).toEqual(['slug']);
        expect(visibleColumns(columns, defaultHidden(columns)).map((entry) => entry.name)).toEqual(['id', 'title']);
    });

    it('never hides a column that is not toggleable', () => {
        expect(visibleColumns(columns, ['id', 'title']).map((entry) => entry.name)).toEqual(['id', 'slug']);
    });

    it('toggles a name in and out', () => {
        expect(toggleHidden(['a'], 'b')).toEqual(['a', 'b']);
        expect(toggleHidden(['a', 'b'], 'a')).toEqual(['b']);
    });

    it('reads only a stored list of text', () => {
        expect(parseHidden('["a"]')).toEqual(['a']);
        expect(parseHidden('{"a":1}')).toBeNull();
        expect(parseHidden('nope')).toBeNull();
        expect(parseHidden(null)).toBeNull();
    });
});

describe('formatting', () => {
    it('formats money and numbers', () => {
        expect(formatMoney(1234.5, 'USD')).toBe('$1,234.50');
        expect(formatMoney(1999, 'USD', 100)).toBe('$19.99');
        expect(formatMoney('abc', 'USD')).toBeNull();
        expect(formatDecimal(1234.567, 1)).toBe('1,234.6');
        expect(formatDecimal(null)).toBeNull();
    });

    it('truncates by characters', () => {
        expect(truncateText('hello', 10)).toEqual({ text: 'hello', truncated: false });
        expect(truncateText('hello world', 5)).toEqual({ text: 'hello…', truncated: true });
        expect(truncateText('hello', null).truncated).toBe(false);
    });

    it('describes times relative to now', () => {
        const now = Date.parse('2026-12-02T12:00:00Z');
        expect(relativeTime('2026-12-02T09:00:00Z', now)).toBe('3 hours ago');
        expect(relativeTime('2026-12-04T12:00:00Z', now)).toBe('in 2 days');
        expect(relativeTime('2026-12-02', now)).toBe('12 hours ago');
        expect(relativeTime('not a date', now)).toBeNull();
    });
});

describe('formatValue and isTruthy', () => {
    it('formats by the column format and leaves the rest alone', () => {
        expect(formatValue({ format: 'money', currency: 'EUR', divideBy: 100 }, 12345)).toBe('€123.45');
        expect(formatValue({ format: 'number', decimals: 2 }, 3)).toBe('3.00');
        expect(formatValue({}, 3)).toBeNull();
    });

    it('reads the truth of database values', () => {
        expect([true, 1, '1', 'true'].every(isTruthy)).toBe(true);
        expect([false, 0, '0', null, 'yes'].some(isTruthy)).toBe(false);
    });
});

describe('columnStorageKey', () => {
    it('is the same for every visit to a table', () => {
        expect(columnStorageKey({ actionsUrl: '/admin/posts/actions' })).toBe(
            'laravel-admin:columns:/admin/posts/actions',
        );
        expect(columnStorageKey({ actionsUrl: null })).toBe('laravel-admin:columns:table');
    });
});
