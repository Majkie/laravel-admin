import type { FieldComponentProps } from '../../../registries';
import { InputBox } from './TextInput';

/** A number input; the value is a number, or empty. */
export default function NumberInput(props: FieldComponentProps) {
    const { value, onChange } = props;
    return (
        <InputBox
            {...props}
            type="number"
            text={typeof value === 'number' || typeof value === 'string' ? String(value) : ''}
            onText={(text) => onChange(text === '' || Number.isNaN(Number(text)) ? '' : Number(text))}
        />
    );
}
