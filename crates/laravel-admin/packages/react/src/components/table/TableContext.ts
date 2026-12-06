import type { TableData } from '@laravel-admin/core';
import { createContext, useContext } from 'react';

export interface TableContextValue {
    table: Pick<TableData, 'actionsUrl'>;
    /** The props to refresh after a cell was saved. */
    only?: string[];
}

/** What the cells of a table need from it: where to save an in-place edit. */
export const TableContext = createContext<TableContextValue | null>(null);

export function useTableContext(): TableContextValue | null {
    return useContext(TableContext);
}
