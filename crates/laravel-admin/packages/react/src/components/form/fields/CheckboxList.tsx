import { fieldOptions, scalarString, t } from '@laravel-admin/core';
import { useId } from 'react';
import { cn } from '../../../lib/utils';
import type { FieldComponentProps } from '../../../registries';
import { Checkbox } from '../../ui/checkbox';
import { Label } from '../../ui/label';
import FieldWrapper, { describedBy } from './FieldWrapper';

const columnClasses: Record<number, string> = {
    1: '',
    2: 'sm:grid-cols-2',
    3: 'sm:grid-cols-2 lg:grid-cols-3',
    4: 'sm:grid-cols-2 lg:grid-cols-4',
};

/** Several choices as checkboxes; the value is the list of the checked options. */
export default function CheckboxList({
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
    const chosen = Array.isArray(value) ? value : [];
    const columns = typeof field.props.columns === 'number' ? field.props.columns : 1;

    function toggle(option: (typeof options)[number], checked: boolean) {
        const others = chosen.filter((item) => scalarString(item) !== scalarString(option.value));
        // Keep the options' own order, so the saved list does not depend on the order of clicks.
        const next = checked ? [...others, option.value] : others;
        onChange(
            options
                .map((entry) => entry.value)
                .filter((entryValue) => next.some((item) => scalarString(item) === scalarString(entryValue))),
        );
    }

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
            <div
                id={id}
                role="group"
                aria-labelledby={`${id}-label`}
                aria-describedby={describedBy(id, error, field.helperText)}
                onBlur={onBlur}
                className={cn('grid gap-x-6 gap-y-2.5', columnClasses[columns])}
            >
                {options.length === 0 && (
                    <p className="text-sm text-muted-foreground">{t('editor.nothing_to_choose')}</p>
                )}
                {options.map((option) => {
                    const optionId = `${id}-${scalarString(option.value)}`;
                    return (
                        <div key={String(option.value)} className="flex items-center gap-2.5">
                            <Checkbox
                                id={optionId}
                                checked={chosen.some((item) => scalarString(item) === scalarString(option.value))}
                                disabled={disabled}
                                aria-invalid={error ? true : undefined}
                                onCheckedChange={(checked) => toggle(option, checked === true)}
                            />
                            <Label htmlFor={optionId} className="font-normal">
                                {option.label}
                            </Label>
                        </div>
                    );
                })}
            </div>
        </FieldWrapper>
    );
}
