import { router } from '@inertiajs/react';
import type { FormDataConvertible } from '@inertiajs/core';
import { columnEndpoint, t } from '@laravel-admin/core';
import { useState } from 'react';
import { toast } from 'sonner';
import type { ColumnComponentProps } from '../../../registries';
import { useTableContext } from '../TableContext';

export interface InlineEdit {
    /** The value to show: the one just chosen while it saves, else the server's. */
    value: unknown;
    /** The row's cell may not be changed. */
    disabled: boolean;
    saving: boolean;
    save: (next: unknown) => void;
}

/**
 * The state of a cell that edits its record in place. The new value shows at once; when the server refuses
 * it (validation, authorization) the cell goes back to the server's value and a toast says why.
 */
export default function useInlineEdit({ column, value, row }: ColumnComponentProps): InlineEdit {
    const context = useTableContext();
    const endpoint = context ? columnEndpoint(context.table, column.name) : null;
    const [chosen, setChosen] = useState<{ value: unknown } | null>(null);
    const disabled = endpoint === null || row.meta?.[column.name]?.disabled === true;

    function save(next: unknown) {
        if (endpoint === null || disabled) return;
        setChosen({ value: next });
        router.post(
            endpoint,
            { key: row.key, value: next as FormDataConvertible },
            {
                only: context?.only,
                preserveScroll: true,
                preserveState: true,
                onError: (errors) => {
                    const message = errors[column.name] ?? Object.values(errors)[0] ?? t('column.save_failed');
                    toast.error(`${column.label}: ${message}`);
                },
                onFinish: () => setChosen(null),
            },
        );
    }

    return { value: chosen ? chosen.value : value, disabled, saving: chosen !== null, save };
}
