import { useId } from 'react';
import { cn } from '../../../lib/utils';
import type { FieldComponentProps } from '../../../registries';
import { Input } from '../../ui/input';
import FieldWrapper, { describedBy } from './FieldWrapper';
import { t } from '@laravel-admin/core';

const HEX = /^#[0-9a-fA-F]{6}$/;

/** A color: the browser's picker, the hex code as text, and optional swatches to pick from. */
export default function ColorPicker({ field, value, error, onChange, onBlur, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const text = typeof value === 'string' ? value : '';
    const swatches = Array.isArray(field.props.swatches) ? (field.props.swatches as string[]) : [];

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
                <input
                    type="color"
                    aria-label={t('editor.picker', { label: field.label })}
                    value={HEX.test(text) ? text : '#000000'}
                    disabled={disabled}
                    onChange={(event) => onChange(event.target.value)}
                    onBlur={onBlur}
                    className="size-9 shrink-0 cursor-pointer rounded-md border border-input bg-transparent p-1 disabled:cursor-not-allowed disabled:opacity-50"
                />
                <Input
                    id={id}
                    name={field.name}
                    value={text}
                    placeholder={field.placeholder ?? '#000000'}
                    disabled={disabled}
                    maxLength={7}
                    spellCheck={false}
                    aria-invalid={error ? true : undefined}
                    aria-describedby={describedBy(id, error, field.helperText)}
                    className="w-32 font-mono"
                    onChange={(event) => onChange(event.target.value)}
                    onBlur={onBlur}
                />
            </div>
            {swatches.length > 0 && (
                <div className="flex flex-wrap gap-1.5" role="group" aria-label={t('editor.suggested_colors')}>
                    {swatches.map((swatch) => (
                        <button
                            key={swatch}
                            type="button"
                            title={swatch}
                            aria-label={swatch}
                            aria-pressed={swatch.toLowerCase() === text.toLowerCase()}
                            disabled={disabled}
                            onClick={() => onChange(swatch)}
                            style={{ backgroundColor: swatch }}
                            className={cn(
                                'size-6 rounded-full border border-black/10 outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50',
                                swatch.toLowerCase() === text.toLowerCase() &&
                                    'ring-2 ring-foreground ring-offset-2 ring-offset-background',
                            )}
                        />
                    ))}
                </div>
            )}
        </FieldWrapper>
    );
}
