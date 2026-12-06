import { XIcon } from 'lucide-react';
import { useId, useState, type KeyboardEvent } from 'react';
import type { FieldComponentProps } from '../../../registries';
import { Badge } from '../../ui/badge';
import FieldWrapper, { describedBy } from './FieldWrapper';
import { t } from '@laravel-admin/core';

/** Free-form tags: type and press Enter or a comma to add one; Backspace on an empty box removes the last. */
export default function TagsInput({ field, value, error, onChange, onBlur, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const [draft, setDraft] = useState('');
    const tags = Array.isArray(value) ? (value as string[]) : [];
    const suggestions = Array.isArray(field.props.suggestions) ? (field.props.suggestions as string[]) : [];
    const max = typeof field.props.maxTags === 'number' ? field.props.maxTags : null;
    const full = max !== null && tags.length >= max;

    function add(raw: string) {
        const tag = raw.trim();
        if (tag === '' || full || tags.includes(tag)) return setDraft('');
        onChange([...tags, tag]);
        setDraft('');
    }

    function key(event: KeyboardEvent<HTMLInputElement>) {
        if (event.key === 'Enter' || event.key === ',') {
            event.preventDefault();
            add(draft);
        } else if (event.key === 'Backspace' && draft === '' && tags.length > 0) {
            onChange(tags.slice(0, -1));
        }
    }

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={error}
            pending={pending}
        >
            <div
                className="flex min-h-9 flex-wrap items-center gap-1.5 rounded-md border border-input px-2 py-1.5 shadow-xs focus-within:border-ring focus-within:ring-[3px] focus-within:ring-ring/50 aria-invalid:border-destructive dark:bg-input/30"
                aria-invalid={error ? true : undefined}
            >
                {tags.map((tag) => (
                    <Badge key={tag} variant="secondary" className="gap-1 pe-1">
                        {tag}
                        <button
                            type="button"
                            aria-label={t('field.remove_tag', { tag })}
                            disabled={disabled}
                            onClick={() => onChange(tags.filter((entry) => entry !== tag))}
                            className="rounded-full p-0.5 outline-none hover:bg-foreground/10 focus-visible:ring-2 focus-visible:ring-ring"
                        >
                            <XIcon className="size-3" aria-hidden />
                        </button>
                    </Badge>
                ))}
                <input
                    id={id}
                    list={suggestions.length > 0 ? `${id}-suggestions` : undefined}
                    value={draft}
                    disabled={disabled || full}
                    placeholder={tags.length === 0 ? (field.placeholder ?? t('field.add_tag')) : undefined}
                    aria-describedby={describedBy(id, error, field.helperText)}
                    onChange={(event) => setDraft(event.target.value)}
                    onKeyDown={key}
                    onBlur={() => {
                        add(draft);
                        onBlur?.();
                    }}
                    className="min-w-24 flex-1 bg-transparent text-base outline-none placeholder:text-muted-foreground md:text-sm"
                />
                {suggestions.length > 0 && (
                    <datalist id={`${id}-suggestions`}>
                        {suggestions
                            .filter((tag) => !tags.includes(tag))
                            .map((tag) => (
                                <option key={tag} value={tag} />
                            ))}
                    </datalist>
                )}
            </div>
        </FieldWrapper>
    );
}
