import { t } from '@laravel-admin/core';
import { useState } from 'react';
import type { ColumnComponentProps } from '../../../registries';
import { Input } from '../../ui/input';
import useInlineEdit from './useInlineEdit';

/** A text box that saves the record when the user leaves it or presses Enter; Escape puts the old text back. */
export default function TextInputColumn(props: ColumnComponentProps) {
    const { column } = props;
    const edit = useInlineEdit(props);
    const saved = edit.value === null || edit.value === undefined ? '' : String(edit.value as string | number);
    const [draft, setDraft] = useState<string | null>(null);
    const text = draft ?? saved;
    const type = typeof column.props.inputType === 'string' ? column.props.inputType : 'text';

    function commit() {
        if (draft !== null && draft !== saved) edit.save(type === 'number' && draft !== '' ? Number(draft) : draft);
        setDraft(null);
    }

    return (
        <Input
            type={type}
            value={text}
            disabled={edit.disabled}
            aria-label={t('table.row_label', { label: column.label, key: props.row.key })}
            placeholder={typeof column.props.placeholder === 'string' ? column.props.placeholder : undefined}
            onChange={(event) => setDraft(event.target.value)}
            onBlur={commit}
            onKeyDown={(event) => {
                if (event.key === 'Enter') event.currentTarget.blur();
                if (event.key === 'Escape') {
                    setDraft(null);
                    event.currentTarget.blur();
                }
            }}
            className="h-8 min-w-32"
        />
    );
}
