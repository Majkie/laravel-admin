import { useId } from 'react';
import type { FieldComponentProps } from '../../../registries';
import { Label } from '../../ui/label';
import { Switch } from '../../ui/switch';
import { describedBy, FieldMessage } from './FieldWrapper';

/** A switch for a boolean, with the label beside it. */
export default function Toggle({ field, value, error, onChange, onBlur, disabled }: FieldComponentProps) {
    const id = useId();
    const checked = value === true;
    const state = checked ? field.props.onLabel : field.props.offLabel;

    return (
        <div className="flex flex-col gap-2">
            <div className="flex items-center gap-2.5">
                <Switch
                    id={id}
                    name={field.name}
                    checked={checked}
                    disabled={disabled}
                    onBlur={onBlur}
                    aria-invalid={error ? true : undefined}
                    aria-describedby={describedBy(id, error, field.helperText)}
                    onCheckedChange={onChange}
                />
                <Label htmlFor={id}>{field.label}</Label>
                {typeof state === 'string' && <span className="text-sm text-muted-foreground">{state}</span>}
            </div>
            <FieldMessage id={id} error={error} helperText={field.helperText} />
        </div>
    );
}
