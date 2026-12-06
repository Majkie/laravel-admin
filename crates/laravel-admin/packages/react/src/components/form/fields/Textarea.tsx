import { useId } from 'react';
import type { FieldComponentProps } from '../../../registries';
import { Textarea as TextareaControl } from '../../ui/textarea';
import FieldWrapper, { describedBy } from './FieldWrapper';

export default function Textarea({ field, value, error, onChange, onBlur, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const rows = typeof field.props.rows === 'number' ? field.props.rows : 4;

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={error}
            pending={pending}
        >
            <TextareaControl
                id={id}
                name={field.name}
                rows={rows}
                value={typeof value === 'string' ? value : ''}
                placeholder={field.placeholder ?? undefined}
                required={field.required}
                disabled={disabled}
                maxLength={typeof field.props.maxLength === 'number' ? field.props.maxLength : undefined}
                aria-invalid={error ? true : undefined}
                aria-describedby={describedBy(id, error, field.helperText)}
                onChange={(event) => onChange(event.target.value)}
                onBlur={onBlur}
            />
        </FieldWrapper>
    );
}
