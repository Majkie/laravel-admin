import type { Column, Row, TableGroup } from '@laravel-admin/core';
import { ChevronRight } from 'lucide-react';
import { cn } from '../../lib/utils';
import { columns as columnRegistry } from '../../registries';
import { TableCell, TableRow } from '../ui/table';
import { formatNumber } from '@laravel-admin/core';

interface GroupHeaderProps {
    group: TableGroup;
    /** The column the rows are grouped by, when the table shows it. */
    column: Column | undefined;
    columnLabel: string | null;
    expanded: boolean;
    span: number;
    onToggle: () => void;
}

/** A full-width row that names a group, counts its rows, and collapses them. */
export default function GroupHeader({ group, column, columnLabel, expanded, span, onToggle }: GroupHeaderProps) {
    const Component = column ? columnRegistry.get(column.type) : null;
    const empty = group.value === null || group.value === undefined || group.value === '';
    const row: Row = {
        key: `group:${group.key}`,
        values: column ? { [column.name]: group.value } : {},
        url: null,
        actions: [],
        bulkActions: [],
    };
    return (
        <TableRow className="bg-muted/40 hover:bg-muted/40">
            <TableCell colSpan={span} className="p-0">
                <button
                    type="button"
                    aria-expanded={expanded}
                    onClick={onToggle}
                    className="flex w-full items-center gap-2 px-4 py-2 text-start text-sm font-medium transition-colors hover:bg-accent/50 focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none focus-visible:ring-inset"
                >
                    <ChevronRight
                        className={cn(
                            'size-4 shrink-0 text-muted-foreground transition-transform',
                            expanded ? 'rotate-90' : 'rtl:rotate-180',
                        )}
                        aria-hidden
                    />
                    {columnLabel && <span className="sr-only">{columnLabel}: </span>}
                    {empty ? (
                        <span className="text-muted-foreground">None</span>
                    ) : Component && column ? (
                        <Component column={column} value={group.value} row={row} />
                    ) : (
                        <span>{String(group.value)}</span>
                    )}
                    <span className="ms-1 rounded-full bg-background px-2 py-0.5 text-xs font-normal text-muted-foreground tabular-nums ring-1 ring-border">
                        {formatNumber(group.count)}
                    </span>
                </button>
            </TableCell>
        </TableRow>
    );
}
