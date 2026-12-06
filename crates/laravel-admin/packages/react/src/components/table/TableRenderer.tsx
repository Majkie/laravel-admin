import { Link } from '@inertiajs/react';
import { headerCheckState, t } from '@laravel-admin/core';
import type { Column, PageSelection, Row, TableGroup, TableSort } from '@laravel-admin/core';
import { ArrowDown, ArrowUp, ChevronsUpDown, GripVertical } from 'lucide-react';
import { Fragment, useState, type ReactNode } from 'react';
import { cn } from '../../lib/utils';
import { columns as columnRegistry } from '../../registries';
import GroupHeader from './GroupHeader';
import SummaryRow from './SummaryRow';
import useRowReorder from './useRowReorder';
import { Checkbox } from '../ui/checkbox';
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from '../ui/table';

interface TableRendererProps {
    columns: Column[];
    rows: Row[];
    empty?: ReactNode;
    footer?: ReactNode;
    /** Current sort, used for the direction indicator and `aria-sort`. */
    sort?: TableSort | null;
    /** Called with the column name when a sortable header is activated. */
    onSort?: (column: string) => void;
    /** Label of the per-row link, shown only for rows that have a `url`. */
    rowLinkLabel?: string;
    /** Renders the actions cell of a row; replaces the per-row link. */
    renderActions?: (row: Row) => ReactNode;
    /** Adds a checkbox column. `state` is how much of the page is selected. */
    selection?: {
        isSelected: (key: string) => boolean;
        state: PageSelection;
        onToggle: (row: Row) => void;
        onTogglePage: () => void;
    };
    /** Rows of the same group sit under a header that collapses them. */
    grouping?: {
        column: string | null;
        label: string | null;
        groups: TableGroup[];
    };
    /** The footer: values of the summarized columns for this page and for every matching row. */
    summaries?: {
        page: Record<string, unknown>;
        total: Record<string, unknown>;
        /** Show the page's row too, because more rows match than the page holds. */
        showPage: boolean;
        totalLabel: string;
    };
    /** A drag handle on each row, when the rows are in the order the user can change. */
    reorder?: {
        enabled: boolean;
        onReorder: (keys: string[], done: (saved: boolean) => void) => void;
    };
    highlight?: ReadonlySet<string>;
}

const noReorder = () => undefined;

function SortIcon({ direction }: { direction: 'asc' | 'desc' | null }) {
    const Component = direction === 'asc' ? ArrowUp : direction === 'desc' ? ArrowDown : ChevronsUpDown;
    return <Component className={`size-3.5 shrink-0 ${direction ? '' : 'opacity-50'}`} aria-hidden />;
}

export default function TableRenderer({
    columns,
    rows,
    empty,
    footer,
    sort = null,
    onSort,
    rowLinkLabel = t('common.edit'),
    renderActions,
    selection,
    grouping,
    summaries,
    reorder,
    highlight,
}: TableRendererProps) {
    const hasLinks = renderActions !== undefined || rows.some((row) => row.url);
    const resolved = columns.map((column) => ({
        column,
        Component: columnRegistry.get(column.type),
    }));
    const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set());
    const reorderable = reorder?.enabled === true;
    const rowLabel = (row: Row) => {
        const first = columns[0] ? row.values[columns[0].name] : null;
        return typeof first === 'string' || typeof first === 'number'
            ? String(first)
            : t('table.row_fallback', { key: row.key });
    };
    const mover = useRowReorder({
        rows,
        enabled: reorderable,
        label: rowLabel,
        onReorder: reorder?.onReorder ?? noReorder,
    });
    const displayRows = reorderable ? mover.rows : rows;
    const leading = (selection ? 1 : 0) + (reorderable ? 1 : 0);
    const span = leading + columns.length + (hasLinks ? 1 : 0);
    const groupColumn = columns.find((column) => column.name === grouping?.column);
    const toggleGroup = (key: string) =>
        setCollapsed((current) => {
            const next = new Set(current);
            if (!next.delete(key)) next.add(key);
            return next;
        });

    return (
        <div className="overflow-hidden rounded-xl border bg-card text-card-foreground shadow-xs">
            {rows.length === 0 ? (
                empty
            ) : (
                <Table
                    className="tabular-nums"
                    containerClassName={summaries ? 'max-h-[min(75vh,60rem)] overflow-y-auto' : undefined}
                >
                    <TableHeader>
                        <TableRow className="bg-muted/50 hover:bg-muted/50">
                            {reorderable && (
                                <TableHead className="w-8 pe-0 ps-3">
                                    <span className="sr-only">Reorder</span>
                                </TableHead>
                            )}
                            {selection && (
                                <TableHead
                                    className={cn(
                                        'pinned-start w-12 min-w-12 pe-3 ps-4',
                                        reorderable && '[--pin-offset:2rem]',
                                        'bg-[color-mix(in_oklab,var(--muted)_50%,var(--card))]',
                                    )}
                                >
                                    <Checkbox
                                        checked={headerCheckState(selection.state)}
                                        onCheckedChange={selection.onTogglePage}
                                        aria-label={t('table.select_all_page')}
                                    />
                                </TableHead>
                            )}
                            {resolved.map(({ column }) => {
                                const direction = sort?.column === column.name ? sort.direction : null;
                                const sortable = column.sortable && onSort;
                                return (
                                    <TableHead
                                        key={column.name}
                                        scope="col"
                                        aria-sort={
                                            column.sortable
                                                ? direction === 'asc'
                                                    ? 'ascending'
                                                    : direction === 'desc'
                                                      ? 'descending'
                                                      : 'none'
                                                : undefined
                                        }
                                        className={`px-4 text-muted-foreground ${column.props.align === 'end' ? 'text-end' : ''}`}
                                    >
                                        {sortable ? (
                                            <button
                                                type="button"
                                                onClick={() => onSort(column.name)}
                                                className={`-mx-2 inline-flex h-7 items-center gap-1.5 rounded-md px-2 font-medium transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none ${
                                                    direction ? 'text-foreground' : ''
                                                }`}
                                            >
                                                {column.label}
                                                <SortIcon direction={direction} />
                                            </button>
                                        ) : (
                                            column.label
                                        )}
                                    </TableHead>
                                );
                            })}
                            {hasLinks && (
                                <TableHead className="pinned-end bg-[color-mix(in_oklab,var(--muted)_50%,var(--card))] px-4">
                                    <span className="sr-only">Actions</span>
                                </TableHead>
                            )}
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {displayRows.map((row, rowIndex) => {
                            const selected = selection?.isSelected(row.key) ?? false;
                            const group =
                                grouping && row.group !== undefined
                                    ? grouping.groups.find((entry) => entry.key === row.group)
                                    : undefined;
                            const startsGroup = group !== undefined && row.group !== displayRows[rowIndex - 1]?.group;
                            const endsGroup = group !== undefined && row.group !== displayRows[rowIndex + 1]?.group;
                            const expanded = group === undefined || !collapsed.has(group.key);
                            const dragging = mover.dragging === row.key || mover.grabbed === row.key;
                            return (
                                <Fragment key={row.key}>
                                    {startsGroup && group && (
                                        <GroupHeader
                                            group={group}
                                            column={groupColumn}
                                            columnLabel={grouping?.label ?? null}
                                            expanded={expanded}
                                            span={span}
                                            onToggle={() => toggleGroup(group.key)}
                                        />
                                    )}
                                    {expanded && (
                                        <TableRow
                                            ref={reorderable ? mover.rowRef(row.key) : undefined}
                                            style={reorderable ? mover.rowStyle(row, rowIndex) : undefined}
                                            className={cn(
                                                'group/row [&[data-live]>td]:motion-safe:animate-live-flash',
                                                dragging && 'relative z-10 bg-card',
                                                row.trashed &&
                                                    'text-muted-foreground [&>:not(.pinned-start,.pinned-end)]:opacity-70 hover:[&>:not(.pinned-start,.pinned-end)]:opacity-100',
                                            )}
                                            data-live={highlight?.has(row.key) ? '' : undefined}
                                            data-trashed={row.trashed ? '' : undefined}
                                            data-state={selected ? 'selected' : undefined}
                                            data-dragging={dragging ? '' : undefined}
                                        >
                                            {reorderable && (
                                                <TableCell className="w-8 pe-0 ps-3">
                                                    <button
                                                        type="button"
                                                        aria-label={t('table.reorder_row', {
                                                            label: rowLabel(row),
                                                        })}
                                                        aria-describedby="reorder-help"
                                                        aria-pressed={mover.grabbed === row.key}
                                                        className={cn(
                                                            'inline-flex size-7 cursor-grab touch-none items-center justify-center rounded-md text-muted-foreground transition-colors select-none hover:bg-accent hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none active:cursor-grabbing',
                                                            dragging && 'cursor-grabbing bg-accent text-foreground',
                                                        )}
                                                        {...mover.handleProps(row, rowIndex)}
                                                    >
                                                        <GripVertical className="size-4" aria-hidden />
                                                    </button>
                                                </TableCell>
                                            )}
                                            {selection && (
                                                <TableCell
                                                    className={cn(
                                                        'pinned-start w-12 min-w-12 bg-card pe-3 ps-4 transition-colors group-hover/row:bg-[color-mix(in_oklab,var(--muted)_50%,var(--card))] group-data-[state=selected]/row:bg-muted',
                                                        reorderable && '[--pin-offset:2rem]',
                                                    )}
                                                >
                                                    <Checkbox
                                                        checked={selected}
                                                        onCheckedChange={() => selection.onToggle(row)}
                                                        aria-label={t('table.select_row', { key: row.key })}
                                                    />
                                                </TableCell>
                                            )}
                                            {resolved.map(({ column, Component }, index) => (
                                                <TableCell
                                                    key={column.name}
                                                    className={`px-4 py-2.5 ${index === 0 ? 'font-medium' : ''} ${column.props.align === 'end' ? 'text-end' : ''}`}
                                                >
                                                    <Component
                                                        column={column}
                                                        value={row.values[column.name]}
                                                        row={row}
                                                    />
                                                    {index === 0 && row.trashed && (
                                                        <span className="ms-2 rounded-sm bg-muted px-1.5 py-0.5 text-xs font-normal text-muted-foreground">
                                                            {t('table.trashed')}
                                                        </span>
                                                    )}
                                                </TableCell>
                                            ))}
                                            {/* Pinned, so a wide table never hides the actions; opaque to cover the cells scrolling under it. */}
                                            {hasLinks && (
                                                <TableCell className="pinned-end bg-card px-3 py-1.5 text-end transition-colors group-hover/row:bg-[color-mix(in_oklab,var(--muted)_50%,var(--card))] group-data-[state=selected]/row:bg-muted">
                                                    {renderActions?.(row)}
                                                    {!renderActions && row.url && (
                                                        <Link
                                                            href={row.url}
                                                            className="rounded-sm px-1 font-medium text-brand underline-offset-4 hover:underline focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none"
                                                        >
                                                            {rowLinkLabel}
                                                        </Link>
                                                    )}
                                                </TableCell>
                                            )}
                                        </TableRow>
                                    )}
                                    {endsGroup &&
                                        expanded &&
                                        group?.summary &&
                                        Object.keys(group.summary).length > 0 && (
                                            <SummaryRow
                                                label={t('table.group_total', {
                                                    group: grouping?.label ?? t('table.group'),
                                                })}
                                                columns={columns}
                                                values={group.summary}
                                                leading={leading}
                                                trailing={hasLinks}
                                                className="border-b bg-muted/20 hover:bg-muted/20"
                                            />
                                        )}
                                </Fragment>
                            );
                        })}
                    </TableBody>
                    {summaries && (
                        <TableFooter className="sticky bottom-0 z-10 bg-[color-mix(in_oklab,var(--muted)_80%,var(--card))] shadow-[0_-1px_0_var(--border)]">
                            {summaries.showPage && (
                                <SummaryRow
                                    label={t('table.this_page')}
                                    columns={columns}
                                    values={summaries.page}
                                    leading={leading}
                                    trailing={hasLinks}
                                    className="border-b hover:bg-transparent"
                                />
                            )}
                            <SummaryRow
                                label={summaries.totalLabel}
                                columns={columns}
                                values={summaries.total}
                                leading={leading}
                                trailing={hasLinks}
                                className="hover:bg-transparent"
                            />
                        </TableFooter>
                    )}
                </Table>
            )}
            {reorderable && (
                <>
                    <p id="reorder-help" className="sr-only">
                        {t('table.reorder_help')}
                    </p>
                    <div role="status" aria-live="polite" className="sr-only">
                        {mover.announcement}
                    </div>
                </>
            )}
            {footer}
        </div>
    );
}
