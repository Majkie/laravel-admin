import { dependencyState, fieldOptions, t } from '@laravel-admin/core';
import { useId } from 'react';
import type { FieldComponentProps } from '../../../registries';
import Combobox from './Combobox';
import type { OptionValue } from './Combobox';
import { useCreateOption } from './CreateOption';
import FieldWrapper, { describedBy } from './FieldWrapper';

/** Several values chosen from a searchable list, shown as removable chips. */
export default function MultiSelect({
    field,
    value,
    error,
    onChange,
    onBlur,
    disabled,
    pending,
    values,
}: FieldComponentProps) {
    const id = useId();
    const url = field.props.optionsUrl;
    const selected = Array.isArray(value) ? (value as OptionValue[]) : [];
    const create = useCreateOption(field, (option) => onChange([...selected, option.value]));

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={error}
            pending={pending}
        >
            <Combobox
                id={id}
                multiple
                options={[...fieldOptions(field), ...create.created]}
                optionsUrl={typeof url === 'string' ? url : null}
                value={selected}
                onChange={onChange}
                disabled={disabled}
                searchState={dependencyState(field, values ?? {})}
                onFieldBlur={onBlur}
                placeholder={field.placeholder ?? t('common.search_placeholder')}
                invalid={Boolean(error)}
                describedBy={describedBy(id, error, field.helperText)}
                onCreate={create.config && !disabled ? create.start : undefined}
                createLabel={create.config?.label}
            />
            {create.dialog}
        </FieldWrapper>
    );
}
