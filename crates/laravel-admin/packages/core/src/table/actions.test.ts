import { describe, expect, it } from 'vitest';
import { actionContext, actionPayload, sortValue } from './actions';
import type { TableData } from '../types';

const table = {
    actionsUrl: '/admin/authors/actions',
    search: ' ann ',
    sort: { column: 'name', direction: 'desc' },
    filters: [
        { name: 'trashed', value: 'only' },
        { name: 'status', value: null },
    ],
    views: { active: 'drafts' },
} as unknown as TableData;

describe('sortValue', () => {
    it('prefixes a descending sort with a minus', () => {
        expect(sortValue({ column: 'name', direction: 'desc' })).toBe('-name');
        expect(sortValue({ column: 'name', direction: 'asc' })).toBe('name');
        expect(sortValue(null)).toBeUndefined();
    });
});

describe('actionContext', () => {
    it('sends the search, filters and view with a header action', () => {
        expect(actionContext(table, [], false)).toEqual({
            sort: '-name',
            query: { search: 'ann', filters: { trashed: 'only' }, view: 'drafts' },
        });
    });

    it('sends only the sort when rows are selected or matched', () => {
        expect(actionContext(table, ['1'], false)).toEqual({ sort: '-name' });
        expect(actionContext(table, [], true)).toEqual({ sort: '-name' });
    });

    it('sends nothing for a table without filters, such as a form page', () => {
        expect(actionContext({ actionsUrl: '/x' } as unknown as TableData, [], false)).toEqual({});
    });
});

describe('actionPayload', () => {
    it('merges the context into the body', () => {
        expect(actionPayload(['1'], { a: 1 }, null, { sort: 'name' })).toEqual({
            keys: ['1'],
            data: { a: 1 },
            sort: 'name',
        });
    });
});
