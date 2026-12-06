import { t } from '../i18n';
import type { MatchingQuery, Row, TableAction, TableData } from '../types';
import { isCursorPaginator } from '../helpers';

/** The keys of the selected rows, each with the names of the bulk actions the server allows for it. */
export type SelectedRows = ReadonlyMap<string, readonly string[]>;

/** Every row of the table's current search and filters is selected, whichever page it is on. */
export interface MatchingSelection {
    /** Identifies the search and filters it was made under; a different one drops it. */
    signature: string;
    total: number;
}

/**
 * A table's selection, kept by the renderer across pages, sorts, searches and filters. Rows are selected
 * one by one, or all at once as "every row that matches".
 */
export interface TableSelection {
    rows: SelectedRows;
    matching: MatchingSelection | null;
}

export type PageSelection = 'none' | 'some' | 'all';

export const emptySelection: TableSelection = { rows: new Map(), matching: null };

/** The search and filters that currently narrow the table, which a "select all matching" action targets. */
export function matchingQuery(table: TableData): MatchingQuery {
    const filters: Record<string, string> = {};
    for (const filter of table.filters) {
        if (filter.value !== null && filter.value !== '') filters[filter.name] = filter.value;
    }
    const search = (table.search ?? '').trim();
    const view = table.views?.active ?? undefined;
    return { ...(search === '' ? {} : { search }), filters, ...(view === undefined ? {} : { view }) };
}

function signature(table: TableData): string {
    return JSON.stringify(matchingQuery(table));
}

/** The "select all matching" selection, unless it was made under another search or filters. */
export function activeMatching(selection: TableSelection, table: TableData): MatchingSelection | null {
    return selection.matching?.signature === signature(table) ? selection.matching : null;
}

/** How many rows are selected: every match, or the rows picked one by one. */
export function selectedCount(selection: TableSelection, table: TableData): number {
    return activeMatching(selection, table)?.total ?? selection.rows.size;
}

export function isSelected(selection: TableSelection, table: TableData, key: string): boolean {
    return activeMatching(selection, table) !== null || selection.rows.has(key);
}

export function pageSelection(selection: TableSelection, table: TableData, rows: Row[]): PageSelection {
    const count = rows.filter((row) => isSelected(selection, table, row.key)).length;
    if (count === 0) return 'none';
    return count === rows.length ? 'all' : 'some';
}

/** The header checkbox state for a page selection: indeterminate when only some rows are selected. */
export function headerCheckState(state: PageSelection): boolean | 'indeterminate' {
    return state === 'all' ? true : state === 'some' ? 'indeterminate' : false;
}

function withRows(rows: Map<string, readonly string[]>): TableSelection {
    return { rows, matching: null };
}

/**
 * Selects or deselects one row. Deselecting a row while every match is selected narrows the selection to
 * the rows of the page, without that row.
 */
export function toggleRow(selection: TableSelection, table: TableData, pageRows: Row[], row: Row): TableSelection {
    const rows = new Map(activeMatching(selection, table) ? pageRows.map(entry) : selection.rows);
    if (!rows.delete(row.key)) rows.set(row.key, row.bulkActions);
    return withRows(rows);
}

/** Selects every row of the page, or deselects them when they all are selected already. */
export function togglePage(selection: TableSelection, table: TableData, pageRows: Row[]): TableSelection {
    if (activeMatching(selection, table)) return emptySelection;
    const rows = new Map(selection.rows);
    if (pageSelection(selection, table, pageRows) === 'all') {
        for (const row of pageRows) rows.delete(row.key);
    } else {
        for (const row of pageRows) rows.set(row.key, row.bulkActions);
    }
    return withRows(rows);
}

function entry(row: Row): [string, readonly string[]] {
    return [row.key, row.bulkActions];
}

/** How many rows match the search and filters, when the table counts them and they do not fit one page. */
export function matchingTotal(table: TableData): number | null {
    return isCursorPaginator(table.rows) || table.rows.total <= table.rows.data.length ? null : table.rows.total;
}

/** Whether "Select all N matching" applies: the page is selected, and more rows match than it shows. */
export function canSelectAllMatching(selection: TableSelection, table: TableData, pageRows: Row[]): boolean {
    return (
        matchingTotal(table) !== null &&
        activeMatching(selection, table) === null &&
        pageSelection(selection, table, pageRows) === 'all'
    );
}

/** Selects every row that matches the table's search and filters, on every page. */
export function selectAllMatching(table: TableData): TableSelection {
    const total = matchingTotal(table);
    return total === null ? emptySelection : { rows: new Map(), matching: { signature: signature(table), total } };
}

export interface BulkAvailability {
    action: TableAction;
    /** How many selected rows the action runs on, or null when every match is selected and it is not known. */
    eligible: number | null;
    selected: number;
}

/**
 * Each bulk action with how many of the selected rows it applies to. The server skips the others, so the
 * bar can warn ("2 of 5 can't be archived") or disable an action that applies to none.
 */
export function bulkAvailability(
    selection: TableSelection,
    table: TableData,
    actions: TableAction[],
): BulkAvailability[] {
    const matching = activeMatching(selection, table);
    const selected = selectedCount(selection, table);
    return actions.map((action) => ({
        action,
        selected,
        eligible: matching ? null : [...selection.rows.values()].filter((names) => names.includes(action.name)).length,
    }));
}

/** "2 of 5 selected will be skipped" for an action that does not apply to the whole selection, else null. */
export function skippedHint({ eligible, selected }: BulkAvailability): string | null {
    if (eligible === null || eligible === selected) return null;
    return t(
        'bulk.skipped',
        { skipped: selected - eligible, selected },
        '{skipped} of {selected} selected will be skipped',
    );
}
