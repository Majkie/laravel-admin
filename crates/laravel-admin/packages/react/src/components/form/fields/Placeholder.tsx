import { useId } from 'react';
import type { FieldComponentProps } from '../../../registries';
import { Label } from '../../ui/label';
import { FieldMessage } from './FieldWrapper';

/** Read-only text inside the form; the server may refresh it as other fields change. */
export default function Placeholder({ field }: FieldComponentProps) {
    const id = useId();
    const content = typeof field.props.content === 'string' ? field.props.content : '';

    return (
        <div className="flex flex-col gap-2">
            <Label id={`${id}-label`}>{field.label}</Label>
            <p aria-labelledby={`${id}-label`} aria-live="polite" className="text-sm whitespace-pre-wrap">
                {content || <span className="text-muted-foreground">—</span>}
            </p>
            <FieldMessage id={id} helperText={field.helperText} />
        </div>
    );
}
