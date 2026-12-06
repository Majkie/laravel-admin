import { isTruthy, t } from '@laravel-admin/core';
import type { ColumnComponentProps } from '../../../registries';
import { Checkbox } from '../../ui/checkbox';
import useInlineEdit from './useInlineEdit';

/** A checkbox that saves the record as it is ticked. */
export default function CheckboxColumn(props: ColumnComponentProps) {
    const edit = useInlineEdit(props);
    return (
        <Checkbox
            checked={isTruthy(edit.value)}
            disabled={edit.disabled}
            aria-label={t('table.row_label', { label: props.column.label, key: props.row.key })}
            onCheckedChange={(checked) => edit.save(checked === true)}
        />
    );
}
