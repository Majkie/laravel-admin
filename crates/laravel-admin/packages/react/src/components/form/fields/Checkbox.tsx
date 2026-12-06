import { useId } from 'react';
import type { FieldComponentProps } from '../../../registries';
import { Checkbox as CheckboxControl } from '../../ui/checkbox';
import { Label } from '../../ui/label';
import { describedBy, FieldMessage } from './FieldWrapper';

export default function Checkbox({ field, value, error, onChange, onBlur, disabled }: FieldComponentProps) {
    const id = useId();

    return (
        <div className="flex flex-col gap-2">
            <div className="flex items-center gap-2.5">
                <CheckboxControl
                    id={id}
                    name={field.name}
                    checked={value === true}
                    disabled={disabled}
                    onBlur={onBlur}
                    aria-invalid={error ? true : undefined}
                    aria-describedby={describedBy(id, error, field.helperText)}
                    onCheckedChange={(checked) => onChange(checked === true)}
                />
                <Label htmlFor={id}>{field.label}</Label>
            </div>
            <FieldMessage id={id} error={error} helperText={field.helperText} />
        </div>
    );
}
