import { describe, expect, it } from 'vitest';
import { emptySelection, headerCheckState, pageSelection, toggleRow, togglePage } from './selection';
import type { Row, TableData } from '../types';

const row = (key: string): Row => ({ key, values: {}, url: null, actions: [], bulkActions: [] });
const rows = [row('1'), row('2'), row('3')];
const table = {
    columns: [],
    filters: [],
    search: null,
    rows: { data: rows, total: 3 },
} as unknown as TableData;

describe('header checkbox state', () => {
    it('is unchecked with no rows selected', () => {
        expect(headerCheckState(pageSelection(emptySelection, table, rows))).toBe(false);
    });

    it('is indeterminate with some rows selected', () => {
        const selection = toggleRow(emptySelection, table, rows, rows[0]);
        expect(pageSelection(selection, table, rows)).toBe('some');
        expect(headerCheckState(pageSelection(selection, table, rows))).toBe('indeterminate');
    });

    it('is checked when every row is selected and clears on toggle', () => {
        const selection = togglePage(emptySelection, table, rows);
        expect(headerCheckState(pageSelection(selection, table, rows))).toBe(true);
        const cleared = togglePage(selection, table, rows);
        expect(headerCheckState(pageSelection(cleared, table, rows))).toBe(false);
    });

    it('selects the whole page from a partial selection', () => {
        const partial = toggleRow(emptySelection, table, rows, rows[1]);
        expect(pageSelection(togglePage(partial, table, rows), table, rows)).toBe('all');
    });
});
