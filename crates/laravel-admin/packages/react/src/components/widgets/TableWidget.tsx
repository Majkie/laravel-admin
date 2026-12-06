import { widgetProps, type TableWidgetProps } from '@laravel-admin/core';
import { useContext } from 'react';
import type { WidgetComponentProps } from '../../registries';
import DataTable from '../table/DataTable';
import { WidgetsPropContext } from './context';

/** A heading above the regular `DataTable`, which reads and writes the table's own query parameters. */
export default function TableWidget({ widget }: WidgetComponentProps) {
    const { heading, table } = widgetProps<TableWidgetProps>(widget);
    const prop = useContext(WidgetsPropContext);

    return (
        <section className="flex flex-col gap-3">
            <h2 className="text-sm font-semibold text-admin-text">{heading}</h2>
            <DataTable table={table} only={prop} />
        </section>
    );
}
