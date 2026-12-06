import type { Column, Row, SummaryKind } from '@laravel-admin/core';
import { columns as columnRegistry } from '../../registries';
import { TableCell, TableRow } from '../ui/table';
import { formatNumber, t } from '@laravel-admin/core';

const kindLabel = (kind: SummaryKind) => t(`summary.${kind}`);

interface SummaryRowProps {
    label: string;
    columns: Column[];
    values: Record<string, unknown>;
    /** Cells before the first column (selection, drag handle). */
    leading: number;
    /** Whether an actions cell follows the columns. */
    trailing: boolean;
    className?: string;
}

function summaryValue(column: Column, value: unknown): unknown {
    if (column.summary === 'average' && typeof value === 'number') return Math.round(value * 100) / 100;
    return value;
}

/** A row of summary values aligned under the table's columns. */
export default function SummaryRow({ label, columns, values, leading, trailing, className }: SummaryRowProps) {
    return (
        <TableRow className={className}>
            {Array.from({ length: leading }, (_, index) => (
                <TableCell key={index} className="p-0" />
            ))}
            {columns.map((column, index) => {
                const shown = column.summary !== undefined && column.name in values;
                const Component = columnRegistry.get(column.type);
                const row: Row = {
                    key: `summary:${column.name}`,
                    values: { [column.name]: values[column.name] },
                    url: null,
                    actions: [],
                    bulkActions: [],
                };
                return (
                    <TableCell
                        key={column.name}
                        className={`px-4 py-2 align-top ${column.props.align === 'end' ? 'text-end' : ''}`}
                    >
                        {index === 0 && (
                            <span className="block text-[0.7rem] font-medium tracking-wide text-muted-foreground uppercase">
                                {label}
                            </span>
                        )}
                        {shown && column.summary !== undefined && (
                            <span className="flex items-baseline gap-1.5 font-medium tabular-nums">
                                {index !== 0 || column.summary !== 'count' ? (
                                    <span className="text-xs font-normal text-muted-foreground">
                                        {kindLabel(column.summary)}
                                    </span>
                                ) : null}
                                {column.summary === 'count' ? (
                                    <span>{formatNumber(Number(values[column.name] ?? 0))}</span>
                                ) : values[column.name] === null ? (
                                    <span className="text-muted-foreground">-</span>
                                ) : (
                                    <Component
                                        column={column}
                                        value={summaryValue(column, values[column.name])}
                                        row={row}
                                    />
                                )}
                            </span>
                        )}
                    </TableCell>
                );
            })}
            {trailing && <TableCell className="sticky end-0 p-0" />}
        </TableRow>
    );
}
