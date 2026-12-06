import { isTruthy, t } from '@laravel-admin/core';
import type { ColumnComponentProps } from '../../../registries';
import { Switch } from '../../ui/switch';
import useInlineEdit from './useInlineEdit';

/** A switch that saves the record as it is flipped. */
export default function ToggleColumn(props: ColumnComponentProps) {
    const edit = useInlineEdit(props);
    return (
        <div className="flex h-6 items-center">
            <Switch
                checked={isTruthy(edit.value)}
                disabled={edit.disabled}
                aria-label={t('table.row_label', { label: props.column.label, key: props.row.key })}
                onCheckedChange={edit.save}
            />
        </div>
    );
}
