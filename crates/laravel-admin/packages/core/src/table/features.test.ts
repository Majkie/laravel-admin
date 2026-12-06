import { describe, expect, it } from 'vitest';
import { formatDateRange, parseDateRange, dateRangeLabel } from './dateRange';
import {
    addNode,
    countConstraints,
    describeQuery,
    newConstraint,
    parseQuery,
    removeNode,
    replaceNode,
    serializeQuery,
    setOp,
    withOperator,
} from './queryBuilder';
import { dropIndex, keyboardTarget, moveItem, sameOrder } from './reorder';
import { nextTableQuery, tableIsFiltered } from './query';
import type { QueryField, SavedView, TableData } from '../types';
import { activeView, currentViewState, savedViewUrl, viewMatches } from './views';

const fields: QueryField[] = [
    {
        name: 'title',
        label: 'Title',
        type: 'text',
        operators: [
            { value: 'contains', label: 'contains', takesValue: true },
            { value: 'is_empty', label: 'is empty', takesValue: false },
        ],
    },
    {
        name: 'status',
        label: 'Status',
        type: 'select',
        operators: [{ value: 'is', label: 'is', takesValue: true }],
        options: [
            { value: 'draft', label: 'Draft' },
            { value: 'published', label: 'Published' },
        ],
    },
];

const table = (extra: Partial<TableData> = {}): TableData =>
    ({
        columns: [],
        filters: [
            {
                type: 'select',
                name: 'status',
                label: 'Status',
                options: [],
                value: null,
                searchable: false,
                optionsUrl: null,
            },
        ],
        searchable: true,
        search: null,
        sort: null,
        params: {
            search: 'search',
            sort: 'sort',
            filters: 'filters',
            page: 'page',
            cursor: 'cursor',
            group: 'group',
            view: 'view',
        },
        rows: { current_page: 1, data: [], last_page: 1, total: 0 } as never,
        actions: [],
        bulkActions: [],
        headerActions: [],
        actionsUrl: null,
        ...extra,
    }) as TableData;

describe('table query', () => {
    it('sets and clears the group and the view, and drops the page', () => {
        const base = table();
        expect(nextTableQuery(base, { group: 'status' }, 'page=3').toString()).toBe('group=status');
        expect(nextTableQuery(base, { group: '' }, 'group=status').toString()).toBe('');
        expect(nextTableQuery(base, { sortBy: 'position' }, 'page=2').toString()).toBe('sort=position');
        expect(nextTableQuery(base, { sortBy: null }, 'sort=position').toString()).toBe('');
        expect(nextTableQuery(base, { view: 'drafts' }, 'page=2&search=x').toString()).toBe('search=x&view=drafts');
        expect(nextTableQuery(base, { reset: true }, 'view=drafts&group=status&filters[status]=a').toString()).toBe(
            'group=status',
        );
    });

    it('counts an active preset view as a filter', () => {
        const views = { param: 'view', presets: [], active: 'drafts', saved: [], savable: false };
        expect(tableIsFiltered(table({ views }))).toBe(true);
        expect(tableIsFiltered(table())).toBe(false);
    });
});

describe('saved views', () => {
    const view = (state: Partial<SavedView['state']>): SavedView => ({
        id: 1,
        name: 'Mine',
        default: false,
        state: { search: null, sort: null, group: null, filters: {}, hidden: [], ...state },
    });

    it('reads the current state of the table, with the hidden columns sorted', () => {
        const current = table({
            search: ' rust ',
            sort: { column: 'title', direction: 'desc' },
            filters: [{ ...table().filters[0], value: 'draft' }],
        });
        expect(currentViewState(current, ['b', 'a'])).toEqual({
            search: 'rust',
            sort: '-title',
            group: null,
            filters: { status: 'draft' },
            hidden: ['a', 'b'],
        });
    });

    it('matches a saved view by search, sort, group and filters, not by hidden columns', () => {
        const current = currentViewState(table({ search: 'rust' }), ['x']);
        expect(viewMatches(view({ search: 'rust', hidden: ['y'] }), current)).toBe(true);
        expect(viewMatches(view({ search: 'other' }), current)).toBe(false);
        expect(viewMatches(view({ search: 'rust', filters: { status: 'draft' } }), current)).toBe(false);
    });

    it('picks the tab to highlight', () => {
        const saved = view({ search: 'rust' });
        const views = { param: 'view', presets: [], active: null, saved: [saved], savable: true };
        expect(activeView(table({ views, search: 'rust' }), [])).toEqual({ kind: 'saved', id: 1 });
        expect(activeView(table({ views }), [])).toEqual({ kind: 'all' });
        expect(activeView(table({ views, search: 'zzz' }), [])).toEqual({ kind: 'custom' });
        expect(activeView(table({ views: { ...views, active: 'drafts' } }), [])).toEqual({
            kind: 'preset',
            slug: 'drafts',
        });
    });

    it('builds the URL of a view over the current parameters', () => {
        const url = savedViewUrl(
            table(),
            { search: 'rust', sort: '-title', group: 'status', filters: { status: 'draft' }, hidden: [] },
            { pathname: '/admin/posts', search: '?page=4&view=old&filters[status]=x&other=1' },
        );
        expect(new URLSearchParams(url.split('?')[1]).get('page')).toBeNull();
        expect(url).toContain('search=rust');
        expect(url).toContain('sort=-title');
        expect(url).toContain('group=status');
        expect(decodeURIComponent(url)).toContain('filters[status]=draft');
        expect(url).toContain('other=1');
        expect(url).not.toContain('view=');
    });
});

describe('query builder', () => {
    it('round-trips the normalized value and ignores garbage', () => {
        const tree = { op: 'or', items: [{ field: 'title', operator: 'contains', value: 'rust' }] };
        expect(parseQuery(JSON.stringify(tree))).toEqual(tree);
        expect(parseQuery('nonsense').items).toEqual([]);
        expect(parseQuery(null).items).toEqual([]);
    });

    it('adds, edits and removes nodes without touching the original', () => {
        const root = parseQuery(null);
        const withTitle = addNode(root, [], newConstraint(fields[0]));
        const nested = addNode(withTitle, [], { op: 'or', items: [] });
        const inner = addNode(nested, [1], newConstraint(fields[1]));
        expect(root.items).toHaveLength(0);
        expect(countConstraints(inner)).toBe(2);
        expect(setOp(inner, [1], 'and').items[1]).toMatchObject({ op: 'and' });
        expect(replaceNode(inner, [0], { field: 'title', operator: 'contains', value: 'x' }).items[0]).toMatchObject({
            value: 'x',
        });
        expect(removeNode(inner, [1, 0]).items[1]).toMatchObject({ items: [] });
        expect(removeNode(inner, [0]).items).toHaveLength(1);
    });

    it('serializes only the complete constraints', () => {
        const tree = {
            op: 'and' as const,
            items: [
                { field: 'title', operator: 'contains', value: '' },
                { field: 'title', operator: 'is_empty' },
                { op: 'or' as const, items: [{ field: 'nope', operator: 'is', value: 'x' }] },
            ],
        };
        expect(serializeQuery(tree, fields)).toBe(
            JSON.stringify({ op: 'and', items: [{ field: 'title', operator: 'is_empty' }] }),
        );
        expect(serializeQuery({ op: 'and', items: [] }, fields)).toBeNull();
    });

    it('drops the value when an operator takes none, and describes the query', () => {
        const constraint = { field: 'title', operator: 'contains', value: 'rust' };
        expect(withOperator(constraint, fields[0], 'is_empty')).toEqual({ field: 'title', operator: 'is_empty' });
        const tree = { op: 'and' as const, items: [constraint, { field: 'status', operator: 'is', value: 'draft' }] };
        expect(describeQuery(tree, fields)).toBe('Title contains rust and 1 more');
    });
});

describe('date ranges', () => {
    const presets = [{ value: 'today', label: 'Today' }];

    it('reads presets and explicit days', () => {
        expect(parseDateRange('today', presets).preset).toBe('today');
        expect(parseDateRange('2026-01-01..', presets)).toEqual({ preset: null, from: '2026-01-01', to: '' });
        expect(parseDateRange('x..y', presets)).toEqual({ preset: null, from: '', to: '' });
    });

    it('formats a custom range and labels the button', () => {
        expect(formatDateRange('2026-01-01', '')).toBe('2026-01-01..');
        expect(formatDateRange('', '')).toBeNull();
        expect(dateRangeLabel('today', presets)).toBe('Today');
        expect(dateRangeLabel('2026-01-01..2026-01-31', presets)).toBe('2026-01-01 to 2026-01-31');
        expect(dateRangeLabel('..2026-01-31', presets)).toBe('Until 2026-01-31');
        expect(dateRangeLabel(null, presets)).toBeNull();
    });
});

describe('reordering', () => {
    it('moves an item and clamps the target', () => {
        expect(moveItem(['a', 'b', 'c'], 0, 2)).toEqual(['b', 'c', 'a']);
        expect(moveItem(['a', 'b', 'c'], 2, -5)).toEqual(['c', 'a', 'b']);
        expect(moveItem(['a', 'b', 'c'], 1, 1)).toEqual(['a', 'b', 'c']);
        expect(sameOrder(['a', 'b'], ['a', 'b'])).toBe(true);
        expect(sameOrder(['a', 'b'], ['b', 'a'])).toBe(false);
    });

    it('finds where a dragged row lands among the others', () => {
        const bounds = [
            [0, 40],
            [40, 80],
            [80, 120],
        ] as const;
        expect(dropIndex(bounds, 0, 20)).toBe(0);
        expect(dropIndex(bounds, 0, 65)).toBe(1);
        expect(dropIndex(bounds, 0, 500)).toBe(2);
        expect(dropIndex(bounds, 2, 30)).toBe(1);
        expect(dropIndex(bounds, 2, -50)).toBe(0);
    });

    it('maps keys to targets', () => {
        expect(keyboardTarget('ArrowUp', 0, 3)).toBe(0);
        expect(keyboardTarget('ArrowDown', 1, 3)).toBe(2);
        expect(keyboardTarget('Home', 2, 3)).toBe(0);
        expect(keyboardTarget('End', 0, 3)).toBe(2);
        expect(keyboardTarget('x', 0, 3)).toBeNull();
    });
});
