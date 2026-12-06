import { nextSortParam } from './query';
import type { SavedView, TableData, ViewState } from '../types';

/** The state a view saves: what narrows and orders the table now, and the columns hidden. */
export function currentViewState(table: TableData, hidden: string[]): ViewState {
    const filters: Record<string, string> = {};
    for (const filter of table.filters) {
        if (filter.value !== null && filter.value !== '') filters[filter.name] = filter.value;
    }
    const sort =
        table.sort === null ? null : table.sort.direction === 'desc' ? `-${table.sort.column}` : table.sort.column;
    const grouping = table.grouping;
    return {
        search: (table.search ?? '').trim() || null,
        sort,
        group: grouping === undefined ? null : (grouping.active ?? (grouping.options.length > 0 ? 'none' : null)),
        filters,
        hidden: [...hidden].sort(),
    };
}

function sameFilters(a: Record<string, string>, b: Record<string, string>): boolean {
    const keys = Object.keys(a);
    return keys.length === Object.keys(b).length && keys.every((key) => a[key] === b[key]);
}

/** Whether the table currently shows what the view saved; the hidden columns are the user's own and do not count. */
export function viewMatches(view: SavedView, current: ViewState): boolean {
    const saved = view.state;
    return (
        (saved.search ?? null) === current.search &&
        (saved.sort ?? null) === current.sort &&
        (saved.group ?? null) === current.group &&
        sameFilters(saved.filters ?? {}, current.filters)
    );
}

export type ActiveView =
    | { kind: 'preset'; slug: string }
    | { kind: 'saved'; id: number }
    | { kind: 'all' }
    | { kind: 'custom' };

/** The tab to highlight: the preset in the URL, a saved view the table matches, "All" with nothing applied, or none. */
export function activeView(table: TableData, hidden: string[]): ActiveView {
    const views = table.views;
    if (views?.active) return { kind: 'preset', slug: views.active };
    const current = currentViewState(table, hidden);
    const saved = views?.saved.find((view) => viewMatches(view, current));
    if (saved) return { kind: 'saved', id: saved.id };
    const bare = current.search === null && Object.keys(current.filters).length === 0;
    return bare ? { kind: 'all' } : { kind: 'custom' };
}

/** The `path?query` URL that shows a saved view: its parameters replace the table's own, other parameters stay. */
export function savedViewUrl(table: TableData, state: ViewState, location: { pathname: string; search?: string }) {
    const query = new URLSearchParams(location.search ?? '');
    const { search, sort, filters, page, cursor, group, view } = table.params;
    for (const key of Array.from(query.keys())) {
        if (key.startsWith(`${filters}[`)) query.delete(key);
    }
    for (const key of [search, sort, page, cursor, group, view]) query.delete(key);
    if (state.search) query.set(search, state.search);
    if (state.sort) query.set(sort, state.sort);
    if (state.group) query.set(group, state.group);
    for (const [name, value] of Object.entries(state.filters ?? {})) {
        if (value !== '') query.set(`${filters}[${name}]`, value);
    }
    const text = query.toString();
    return text === '' ? location.pathname : `${location.pathname}?${text}`;
}

/** The sort query value of the table's current sort, as a view stores it. */
export function sortParam(table: TableData): string | null {
    return table.sort === null
        ? null
        : table.sort.direction === 'desc'
          ? `-${table.sort.column}`
          : nextSortParam(null, table.sort.column);
}
