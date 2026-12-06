import { fieldOptions, isMultiple, optionValue, scalarString } from '@laravel-admin/core';
import { useId } from 'react';
import type { FieldComponentProps } from '../../../registries';
import { ToggleGroup, ToggleGroupItem } from '../../ui/toggle-group';
import FieldWrapper, { describedBy } from './FieldWrapper';

/** Choices as a row of buttons: one at a time, or several when the field is multiple. */
export default function ToggleButtons({
    field,
    value,
    error,
    onChange,
    onBlur,
    disabled,
    pending,
}: FieldComponentProps) {
    const id = useId();
    const options = fieldOptions(field);
    const multiple = isMultiple(field);
    const common = {
        id,
        variant: 'outline' as const,
        disabled,
        'aria-labelledby': `${id}-label`,
        'aria-invalid': error ? true : undefined,
        'aria-describedby': describedBy(id, error, field.helperText),
        onBlur,
        className: 'flex-wrap',
    };
    const items = options.map((option) => (
        <ToggleGroupItem key={String(option.value)} value={scalarString(option.value)}>
            {option.label}
        </ToggleGroupItem>
    ));

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={error}
            pending={pending}
            group
        >
            {multiple ? (
                <ToggleGroup
                    {...common}
                    type="multiple"
                    value={(Array.isArray(value) ? value : []).map(scalarString)}
                    onValueChange={(raws) => onChange(raws.flatMap((raw) => optionValue(field, raw) ?? []))}
                >
                    {items}
                </ToggleGroup>
            ) : (
                <ToggleGroup
                    {...common}
                    type="single"
                    value={scalarString(value)}
                    onValueChange={(raw) => onChange(raw === '' ? null : optionValue(field, raw))}
                >
                    {items}
                </ToggleGroup>
            )}
        </FieldWrapper>
    );
}
