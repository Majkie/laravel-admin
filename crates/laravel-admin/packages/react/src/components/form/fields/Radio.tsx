import { fieldOptions, optionValue, scalarString } from '@laravel-admin/core';
import { useId } from 'react';
import { cn } from '../../../lib/utils';
import type { FieldComponentProps } from '../../../registries';
import { Label } from '../../ui/label';
import { RadioGroup, RadioGroupItem } from '../../ui/radio-group';
import FieldWrapper, { describedBy } from './FieldWrapper';

/** One choice out of a few, as radio buttons; arrow keys move between them. */
export default function Radio({ field, value, error, onChange, onBlur, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const inline = field.props.inline === true;
    const descriptions = (field.props.descriptions ?? {}) as Record<string, string>;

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
            <RadioGroup
                id={id}
                name={field.name}
                value={scalarString(value)}
                disabled={disabled}
                aria-labelledby={`${id}-label`}
                aria-invalid={error ? true : undefined}
                aria-describedby={describedBy(id, error, field.helperText)}
                onValueChange={(raw) => onChange(optionValue(field, raw))}
                onBlur={onBlur}
                className={cn(inline ? 'flex flex-wrap gap-x-6 gap-y-2' : 'gap-2.5')}
            >
                {fieldOptions(field).map((option) => {
                    const optionId = `${id}-${scalarString(option.value)}`;
                    const description = descriptions[scalarString(option.value)];
                    return (
                        <div key={String(option.value)} className="flex items-start gap-2.5">
                            <RadioGroupItem
                                id={optionId}
                                value={scalarString(option.value)}
                                className="mt-0.5"
                                aria-describedby={description ? `${optionId}-description` : undefined}
                            />
                            <div className="flex flex-col gap-0.5">
                                <Label htmlFor={optionId} className="font-normal">
                                    {option.label}
                                </Label>
                                {description && (
                                    <span id={`${optionId}-description`} className="text-sm text-muted-foreground">
                                        {description}
                                    </span>
                                )}
                            </div>
                        </div>
                    );
                })}
            </RadioGroup>
        </FieldWrapper>
    );
}
