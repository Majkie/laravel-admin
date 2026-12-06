import { LoaderCircle } from 'lucide-react';
import type { ReactNode } from 'react';
import { cn } from '../../../lib/utils';
import { Label } from '../../ui/label';
import { t } from '@laravel-admin/core';

interface FieldWrapperProps {
    id: string;
    label: string;
    required?: boolean;
    helperText?: string | null;
    error?: string;
    /** The server is checking the field: shows a small spinner and tells assistive technology. */
    pending?: boolean;
    /** The control is a group of inputs (radios, checkboxes): the label names the group instead of one input. */
    group?: boolean;
    children: ReactNode;
}

/**
 * Helper text or, when there is one, the error; ids match `describedBy`.
 *
 * The message sits in a live region that is always mounted, so an error that appears after the user leaves
 * the field is announced.
 */
export function FieldMessage({ id, error, helperText }: { id: string; error?: string; helperText?: string | null }) {
    return (
        <div aria-live="polite" className="empty:hidden">
            {error ? (
                <p id={`${id}-error`} className="text-sm text-destructive">
                    {error}
                </p>
            ) : helperText ? (
                <p id={`${id}-help`} className="text-sm text-pretty text-muted-foreground">
                    {helperText}
                </p>
            ) : null}
        </div>
    );
}

/** Label, helper text and error message shared by field components. */
export default function FieldWrapper({
    id,
    label,
    required,
    helperText,
    error,
    pending,
    group,
    children,
}: FieldWrapperProps) {
    return (
        <div className="flex flex-col gap-2" aria-busy={pending || undefined}>
            <Label id={group ? `${id}-label` : undefined} htmlFor={group ? undefined : id}>
                {label}
                {!required && <span className="font-normal text-muted-foreground">(optional)</span>}
                {pending && (
                    <span role="status" className="ms-1 inline-flex items-center text-muted-foreground">
                        <LoaderCircle className="size-3.5 animate-spin motion-reduce:animate-none" aria-hidden />
                        <span className="sr-only">{t('field.checking')}</span>
                    </span>
                )}
            </Label>
            {children}
            <FieldMessage id={id} error={error} helperText={helperText} />
        </div>
    );
}

/** Shared control styling for boxes that are not an `Input`, such as the combobox. */
export function inputClasses(error?: string) {
    return cn(
        'w-full rounded-md border border-input bg-transparent px-3 text-base shadow-xs transition-[color,box-shadow] outline-none placeholder:text-muted-foreground md:text-sm dark:bg-input/30',
        'focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50',
        error && 'border-destructive ring-destructive/20 dark:ring-destructive/40',
    );
}

export function describedBy(id: string, error?: string, helperText?: string | null) {
    return error ? `${id}-error` : helperText ? `${id}-help` : undefined;
}
