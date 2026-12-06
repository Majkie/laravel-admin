import { describe, expect, it } from 'vitest';
import { entryItems, entryLabel, entryText, entryUrl, valueAt } from './infolist';

describe('infolist helpers', () => {
    it('reads nested paths', () => {
        expect(valueAt({ author: { name: 'Ada' } }, 'author.name')).toBe('Ada');
        expect(valueAt({ author: null }, 'author.name')).toBeNull();
        expect(valueAt({ a: 1 }, 'b')).toBeNull();
    });

    it('maps option values to labels', () => {
        const props = { options: [{ value: 'draft', label: 'Draft' }] };
        expect(entryLabel(props, 'draft')).toBe('Draft');
        expect(entryLabel(props, 'other')).toBe('other');
        expect(entryText(props, 'draft')).toBe('Draft');
    });

    it('formats money, numbers, and dates', () => {
        expect(entryText({ format: 'money', currency: 'USD', divideBy: 100 }, 1999)).toContain('19.99');
        expect(entryText({ format: 'number', decimals: 1 }, 1234.56)).toBe('1,234.6');
        expect(entryText({ format: 'date' }, '2026-12-02T10:30:00Z')).toBe('2026-12-02');
    });

    it('applies prefix, suffix and limit', () => {
        expect(entryText({ prefix: '#', suffix: ' pts' }, 4)).toBe('#4 pts');
        expect(entryText({ limit: 5 }, 'abcdefghij')).toBe('abcde…');
        expect(entryText({}, null)).toBe('');
    });

    it('lists values', () => {
        expect(entryItems({}, ['a', 'b'])).toEqual(['a', 'b']);
        expect(entryItems({}, 'a')).toEqual(['a']);
        expect(entryItems({}, null)).toEqual([]);
    });

    it('accepts only safe urls', () => {
        expect(entryUrl({ url: true }, 'https://example.com')).toBe('https://example.com');
        expect(entryUrl({ url: true }, 'javascript:alert(1)')).toBeNull();
        expect(entryUrl({ url: '/posts' }, 'x')).toBe('/posts');
        expect(entryUrl({}, 'https://example.com')).toBeNull();
    });
});
