import { EyeIcon, EyeOffIcon } from 'lucide-react';
import { useId, useState } from 'react';
import { cn } from '../../../lib/utils';
import type { FieldComponentProps } from '../../../registries';
import { Input } from '../../ui/input';
import FieldWrapper, { describedBy } from './FieldWrapper';
import { t } from '@laravel-admin/core';

const inputTypes = ['text', 'email', 'password', 'number', 'url', 'tel'];

/** A short text next to the input, such as a currency sign or a unit. */
function Adornment({ children, side }: { children: string; side: 'start' | 'end' }) {
    return (
        <span
            className={cn(
                'flex items-center border border-input bg-muted px-3 text-sm whitespace-nowrap text-muted-foreground shadow-xs',
                side === 'start' ? 'rounded-s-md border-e-0' : 'rounded-e-md border-s-0',
            )}
        >
            {children}
        </span>
    );
}

export interface InputBoxProps extends FieldComponentProps {
    /** Forces the input's type; text inputs follow the field's `inputType`. */
    type?: string;
    /** What the input holds as text. */
    text: string;
    onText: (text: string) => void;
}

/** The input, with the prefix, suffix, character counter and password reveal the field asks for. */
export function InputBox({ field, error, onBlur, disabled, pending, type, text, onText }: InputBoxProps) {
    const id = useId();
    const requested = type ?? field.props.inputType;
    const kind = typeof requested === 'string' && inputTypes.includes(requested) ? requested : 'text';
    const [revealed, setRevealed] = useState(false);
    const password = kind === 'password';
    const prefix = typeof field.props.prefix === 'string' ? field.props.prefix : null;
    const suffix = typeof field.props.suffix === 'string' ? field.props.suffix : null;
    const maxLength = typeof field.props.maxLength === 'number' ? field.props.maxLength : undefined;
    const number = kind === 'number';

    const input = (
        <Input
            id={id}
            name={field.name}
            type={password && revealed ? 'text' : kind}
            value={text}
            placeholder={field.placeholder ?? undefined}
            required={field.required}
            disabled={disabled}
            maxLength={maxLength}
            min={number ? numberProp(field.props.min) : undefined}
            max={number ? numberProp(field.props.max) : undefined}
            step={number ? numberProp(field.props.step) : undefined}
            inputMode={number ? 'decimal' : undefined}
            autoComplete={
                typeof field.props.autocomplete === 'string'
                    ? field.props.autocomplete
                    : password
                      ? 'new-password'
                      : undefined
            }
            readOnly={field.props.readOnly === true || undefined}
            aria-invalid={error ? true : undefined}
            aria-describedby={describedBy(id, error, field.helperText)}
            className={cn(
                (prefix || suffix) && 'min-w-0 flex-1',
                prefix && 'rounded-s-none',
                suffix && 'rounded-e-none',
                password && 'pe-10',
            )}
            onChange={(event) => onText(event.target.value)}
            onBlur={onBlur}
        />
    );

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={error}
            pending={pending}
        >
            {prefix || suffix ? (
                <div className="flex">
                    {prefix && <Adornment side="start">{prefix}</Adornment>}
                    {input}
                    {suffix && <Adornment side="end">{suffix}</Adornment>}
                </div>
            ) : password ? (
                <div className="relative">
                    {input}
                    <button
                        type="button"
                        aria-label={revealed ? t('field.password_hide') : t('field.password_show')}
                        aria-pressed={revealed}
                        disabled={disabled}
                        onClick={() => setRevealed((current) => !current)}
                        className="absolute inset-y-0 end-0 flex w-10 items-center justify-center rounded-e-md text-muted-foreground outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
                    >
                        {revealed ? (
                            <EyeOffIcon className="size-4" aria-hidden />
                        ) : (
                            <EyeIcon className="size-4" aria-hidden />
                        )}
                    </button>
                </div>
            ) : (
                input
            )}
            {maxLength !== undefined && field.props.characterCount === true && (
                <p
                    aria-hidden
                    className={cn(
                        'text-end text-xs text-muted-foreground tabular-nums',
                        Array.from(text).length >= maxLength && 'text-destructive',
                    )}
                >
                    <bdi dir="ltr">
                        {Array.from(text).length} / {maxLength}
                    </bdi>
                </p>
            )}
        </FieldWrapper>
    );
}

function numberProp(value: unknown): number | undefined {
    return typeof value === 'number' ? value : undefined;
}

export default function TextInput(props: FieldComponentProps) {
    const { value, onChange } = props;
    return (
        <InputBox
            {...props}
            text={typeof value === 'string' || typeof value === 'number' ? String(value) : ''}
            onText={onChange}
        />
    );
}
