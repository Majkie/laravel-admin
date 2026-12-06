import { dependencyState, fieldOptions, optionValue, scalarString, t } from '@laravel-admin/core';
import { Plus } from 'lucide-react';
import { useId } from 'react';
import type { FieldComponentProps } from '../../../registries';
import Button from '../../Button';
import Combobox from './Combobox';
import { useCreateOption } from './CreateOption';
import { Select as SelectRoot, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../../ui/select';
import FieldWrapper, { describedBy } from './FieldWrapper';

// Radix has no empty item value, so "no selection" needs a stand-in.
const NONE = '__none__';

export default function Select(props: FieldComponentProps) {
    // A relationship select that searches the server as the user types, instead of listing every row.
    return props.field.props.searchable === true ? <SearchableSelect {...props} /> : <NativeSelect {...props} />;
}

function SearchableSelect({ field, value, error, onChange, onBlur, disabled, pending, values }: FieldComponentProps) {
    const id = useId();
    const url = field.props.optionsUrl;
    const create = useCreateOption(field, (option) => onChange(option.value));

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
                options={[...fieldOptions(field), ...create.created]}
                optionsUrl={typeof url === 'string' ? url : null}
                value={value === null || value === undefined || value === '' ? [] : [value as string | number]}
                onChange={(selected) => onChange(selected[0] ?? null)}
                placeholder={
                    field.placeholder ??
                    (field.required ? t('common.search_placeholder') : t('combobox.search_or_empty'))
                }
                required={field.required}
                disabled={disabled}
                invalid={Boolean(error)}
                describedBy={describedBy(id, error, field.helperText)}
                searchState={dependencyState(field, values ?? {})}
                onFieldBlur={onBlur}
                onCreate={create.config && !disabled ? create.start : undefined}
                createLabel={create.config?.label}
            />
            {create.dialog}
        </FieldWrapper>
    );
}

function NativeSelect({ field, value, error, onChange, onBlur, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const create = useCreateOption(field, (option) => onChange(option.value));
    const options = [...fieldOptions(field), ...create.created];
    const current = scalarString(value);

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={error}
            pending={pending}
        >
            <div className="flex items-center gap-2">
                <SelectRoot
                    name={field.name}
                    value={current === '' ? NONE : current}
                    disabled={disabled}
                    onValueChange={(next) => onChange(next === NONE ? null : optionValue(field, next))}
                >
                    <SelectTrigger
                        id={id}
                        className="w-full"
                        onBlur={onBlur}
                        aria-invalid={error ? true : undefined}
                        aria-describedby={describedBy(id, error, field.helperText)}
                    >
                        <SelectValue placeholder={field.placeholder ?? t('common.select')} />
                    </SelectTrigger>
                    <SelectContent position="popper">
                        {!field.required && (
                            <SelectItem value={NONE} className="text-muted-foreground">
                                {field.placeholder ?? t('common.none')}
                            </SelectItem>
                        )}
                        {options.map((option) => (
                            <SelectItem key={String(option.value)} value={String(option.value)}>
                                {option.label}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </SelectRoot>
                {create.config && !disabled && (
                    <Button
                        variant="secondary"
                        size="icon"
                        onClick={create.start}
                        aria-label={create.config.label}
                        title={create.config.label}
                    >
                        <Plus aria-hidden />
                    </Button>
                )}
            </div>
            {create.dialog}
        </FieldWrapper>
    );
}
