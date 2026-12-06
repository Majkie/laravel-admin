import type { TableData, TableSort } from '../types';

export interface TableChange {
    search?: string | null;
    /** Column name to sort by; repeating the active column cycles asc -> desc -> none. */
    sort?: string;
    /** The sort query value itself (`title`, `-title`), or null to drop it. */
    sortBy?: string | null;
    filter?: { name: string; value: string | null };
    page?: number;
    /** Column to group by; an empty string drops the parameter, and `none` ungroups a table that groups by default. */
    group?: string | null;
    /** Slug of a preset view; null shows every row. */
    view?: string | null;
    /** Drop search, sort, filters, view, page and cursor for this table. */
    reset?: boolean;
}

/** Next `sort` query value (`title`, `-title`, or null) after activating `column`. */
export function nextSortParam(current: TableSort | null, column: string): string | null {
    if (current?.column !== column) return column;
    return current.direction === 'asc' ? `-${column}` : null;
}

/**
 * Applies a change to the current query string and returns the new params. Params that belong
 * to other tables or the host page are preserved. Changing search, sort or a filter drops the page and cursor.
 */
export function nextTableQuery(table: TableData, change: TableChange, currentSearch = ''): URLSearchParams {
    const query = new URLSearchParams(currentSearch);
    const { search, sort, filters, page, cursor, group, view } = table.params;
    const filterPrefix = `${filters}[`;

    const assign = (key: string, value: string | null | undefined) => {
        if (value === null || value === undefined || value.trim() === '') query.delete(key);
        else query.set(key, value);
    };
    const clearFilters = () => {
        for (const key of Array.from(query.keys())) {
            if (key.startsWith(filterPrefix)) query.delete(key);
        }
    };

    if (change.reset) {
        query.delete(search);
        query.delete(sort);
        query.delete(page);
        query.delete(cursor);
        query.delete(view);
        clearFilters();
        return query;
    }

    let resetsPage = false;
    if (change.search !== undefined) {
        assign(search, change.search);
        resetsPage = true;
    }
    if (change.sort !== undefined) {
        assign(sort, nextSortParam(table.sort, change.sort));
        resetsPage = true;
    }
    if (change.sortBy !== undefined) {
        assign(sort, change.sortBy);
        resetsPage = true;
    }
    if (change.group !== undefined) {
        assign(group, change.group);
        resetsPage = true;
    }
    if (change.view !== undefined) {
        assign(view, change.view);
        resetsPage = true;
    }
    if (change.filter) {
        assign(`${filterPrefix}${change.filter.name}]`, change.filter.value);
        resetsPage = true;
    }

    if (resetsPage) {
        query.delete(page);
        query.delete(cursor);
    } else if (change.page !== undefined) assign(page, change.page > 1 ? String(change.page) : null);

    return query;
}

/** Same as `nextTableQuery`, returned as a `path?query` URL for the current location. */
export function tableUrl(table: TableData, change: TableChange, location: { pathname: string; search?: string }) {
    const query = nextTableQuery(table, change, location.search ?? '').toString();
    return query === '' ? location.pathname : `${location.pathname}?${query}`;
}

/** True when a search term or filter narrows the rows (sorting does not). */
export function tableIsFiltered(table: TableData): boolean {
    return (
        (table.search ?? '').trim() !== '' ||
        table.filters.some((filter) => (filter.value ?? '') !== '') ||
        (table.views?.active ?? null) !== null
    );
}

/** True when anything at all (search, filter or sort) is applied. */
export function tableHasQuery(table: TableData): boolean {
    return tableIsFiltered(table) || table.sort !== null;
}
