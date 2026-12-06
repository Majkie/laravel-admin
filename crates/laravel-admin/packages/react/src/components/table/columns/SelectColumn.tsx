import { scalarString, t } from '@laravel-admin/core';
import type { ColumnComponentProps } from '../../../registries';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../../ui/select';
import useInlineEdit from './useInlineEdit';

/** A dropdown that saves the record with the chosen option. */
export default function SelectColumn(props: ColumnComponentProps) {
    const { column } = props;
    const edit = useInlineEdit(props);
    const options = Array.isArray(column.props.options)
        ? (column.props.options as { value: string | number; label: string }[])
        : [];
    const current = edit.value === null || edit.value === undefined ? '' : scalarString(edit.value);

    return (
        <Select
            value={current}
            disabled={edit.disabled}
            onValueChange={(raw) =>
                edit.save(options.find((option) => scalarString(option.value) === raw)?.value ?? raw)
            }
        >
            <SelectTrigger
                size="sm"
                aria-label={t('table.row_label', { label: column.label, key: props.row.key })}
                className="min-w-28 bg-transparent"
            >
                <SelectValue placeholder="—" />
            </SelectTrigger>
            <SelectContent position="popper">
                {options.map((option) => (
                    <SelectItem key={String(option.value)} value={scalarString(option.value)}>
                        {option.label}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}
