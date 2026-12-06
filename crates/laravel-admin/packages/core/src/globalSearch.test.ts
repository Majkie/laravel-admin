import { describe, expect, it } from 'vitest';
import {
    detailLine,
    flattenResults,
    matchesQuery,
    parseRecent,
    pushRecent,
    searchable,
    searchRequestUrl,
} from './globalSearch';

describe('global search helpers', () => {
    it('searches from two characters', () => {
        expect(searchable('a')).toBe(false);
        expect(searchable(' a ')).toBe(false);
        expect(searchable('ab')).toBe(true);
    });

    it('encodes the term', () => {
        expect(searchRequestUrl('/admin/-/search', ' a&b c ')).toBe('/admin/-/search?q=a%26b%20c');
    });

    it('joins details', () => {
        expect(
            detailLine([
                { label: 'Slug', value: 'a' },
                { label: 'Status', value: 'draft' },
            ]),
        ).toBe('Slug: a · Status: draft');
        expect(detailLine([])).toBe('');
    });

    it('matches page labels without case', () => {
        expect(matchesQuery('Blog posts', 'POST')).toBe(true);
        expect(matchesQuery('Blog posts', 'tags')).toBe(false);
        expect(matchesQuery('Blog posts', '  ')).toBe(true);
    });

    it('keeps recent items unique, newest first, and limited', () => {
        let recent = pushRecent([], { title: 'A', url: '/a' }, 2);
        recent = pushRecent(recent, { title: 'B', url: '/b' }, 2);
        recent = pushRecent(recent, { title: 'A again', url: '/a' }, 2);
        expect(recent.map((item) => item.url)).toEqual(['/a', '/b']);
        recent = pushRecent(recent, { title: 'C', url: '/c' }, 2);
        expect(recent.map((item) => item.url)).toEqual(['/c', '/a']);
    });

    it('reads stored recents defensively', () => {
        expect(parseRecent(null)).toEqual([]);
        expect(parseRecent('not json')).toEqual([]);
        expect(parseRecent('{"a":1}')).toEqual([]);
        expect(parseRecent('[{"title":"A","url":"/a"},{"x":1}]')).toEqual([{ title: 'A', url: '/a' }]);
    });

    it('flattens groups in order', () => {
        const result = (key: string) => ({ key, title: key, details: [], url: `/${key}` });
        const groups = [
            { resource: 'a', label: 'A', icon: null, results: [result('1'), result('2')] },
            { resource: 'b', label: 'B', icon: null, results: [result('3')] },
        ];
        expect(flattenResults(groups).map((item) => item.key)).toEqual(['1', '2', '3']);
    });
});
