import { fetchOptions, fetchOptionsByIds, filterOptions, t } from '@laravel-admin/core';
import type { FieldOption } from '@laravel-admin/core';
import { Check, ChevronDown, Plus, X } from 'lucide-react';
import { useEffect, useId, useMemo, useRef, useState } from 'react';
import type { FocusEvent, KeyboardEvent } from 'react';

export type OptionValue = string | number;

export interface ComboboxProps {
    /** Id of the text input, so a `<label htmlFor>` names the control. */
    id: string;
    /** Every option when `optionsUrl` is absent; otherwise the options already known, such as the selected ones. */
    options: FieldOption[];
    /** Where to search options on the server as the user types: `GET {url}?search=..` answering `{ options, hasMore }`. */
    optionsUrl?: string | null;
    multiple?: boolean;
    /** The selected values: none, or one when `multiple` is off. */
    value: OptionValue[];
    onChange: (value: OptionValue[]) => void;
    placeholder?: string;
    /** A single selection cannot be cleared when it is required. */
    required?: boolean;
    disabled?: boolean;
    invalid?: boolean;
    describedBy?: string;
    /** Names the control when there is no visible `<label>`. */
    ariaLabel?: string;
    /** Class names for the box around the input (and chips). */
    className?: string;
    /**
     * The values of the other fields the server's search depends on, sent with every search. When it changes
     * the open list searches again.
     */
    searchState?: Record<string, unknown> | null;
    /** Called when focus leaves the control, for forms that validate a field when the user leaves it. */
    onFieldBlur?: () => void;
    onCreate?: () => void;
    createLabel?: string;
}

const SEARCH_DELAY = 250;

type Remote =
    | { state: 'idle' }
    | { state: 'loading'; options: FieldOption[]; hasMore: boolean }
    | { state: 'ready'; options: FieldOption[]; hasMore: boolean }
    | { state: 'failed'; options: FieldOption[]; hasMore: boolean };

const box =
    'flex min-h-9 w-full flex-wrap items-center gap-1.5 rounded-md border bg-transparent px-2 py-1 text-sm shadow-xs transition-[color,box-shadow] focus-within:border-ring focus-within:ring-[3px] focus-within:ring-ring/50 dark:bg-input/30';

/**
 * A searchable single or multiple select (the ARIA 1.2 combobox with a listbox popup).
 *
 * With `optionsUrl` the options are fetched from the server as the user types (debounced, and abortable
 * when the search changes); without it the given `options` are filtered locally.
 */
export default function Combobox({
    id,
    options,
    optionsUrl,
    multiple = false,
    value,
    onChange,
    placeholder,
    required,
    disabled,
    invalid,
    describedBy,
    ariaLabel,
    className = '',
    searchState = null,
    onFieldBlur,
    onCreate,
    createLabel = t('common.create'),
}: ComboboxProps) {
    const listId = useId();
    const statusId = useId();
    const root = useRef<HTMLDivElement>(null);
    const input = useRef<HTMLInputElement>(null);
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [active, setActive] = useState(0);
    const [remote, setRemote] = useState<Remote>({ state: 'idle' });
    // Labels of options seen in results, so a chosen row keeps its label when the results change.
    const [seen, setSeen] = useState<Record<string, string>>({});
    // Selected values the server has been asked to label, so a prefilled value shows its label, not its key.
    const [asked, setAsked] = useState<Record<string, true>>({});
    const searchKey = JSON.stringify(searchState);

    const optionId = (index: number) => `${listId}-${index}`;
    const knownLabel = (selected: OptionValue) =>
        seen[String(selected)] ?? options.find((option) => String(option.value) === String(selected))?.label;
    const labelOf = (selected: OptionValue) => {
        const known = knownLabel(selected);
        if (known !== undefined) return known;
        // Until the lookup answers, a key would read as the label.
        return optionsUrl && asked[String(selected)] === undefined ? '…' : String(selected);
    };

    // A value the control was given without its label, such as the prefilled value of an action's dialog,
    // is labelled with one request for all such values: no search, and no query per table row.
    const unlabelled = value.filter((selected) => knownLabel(selected) === undefined).map(String);
    const unlabelledKey = unlabelled.join('\u0000');
    useEffect(() => {
        if (!optionsUrl || unlabelledKey === '') return;
        const keys = unlabelledKey.split('\u0000');
        const controller = new AbortController();
        fetchOptionsByIds(optionsUrl, keys, controller.signal)
            .then((found) => {
                setSeen((current) => ({
                    ...current,
                    ...Object.fromEntries(found.map((option) => [String(option.value), option.label])),
                }));
                setAsked((current) => ({ ...current, ...Object.fromEntries(keys.map((key) => [key, true as const])) }));
            })
            .catch(() => {
                if (!controller.signal.aborted) {
                    setAsked((current) => ({
                        ...current,
                        ...Object.fromEntries(keys.map((key) => [key, true as const])),
                    }));
                }
            });
        return () => controller.abort();
    }, [optionsUrl, unlabelledKey]);

    // Search the server for the current query. The first page (blank query) loads at once; typing is debounced.
    useEffect(() => {
        if (!open || !optionsUrl) return;
        const controller = new AbortController();
        const timer = window.setTimeout(
            () => {
                setRemote((current) => ({
                    state: 'loading',
                    options: current.state === 'idle' ? [] : current.options,
                    hasMore: current.state === 'idle' ? false : current.hasMore,
                }));
                fetchOptions(optionsUrl, query, controller.signal, searchKey === 'null' ? null : searchState)
                    .then((page) => setRemote({ state: 'ready', ...page }))
                    .catch(() => {
                        if (!controller.signal.aborted) setRemote({ state: 'failed', options: [], hasMore: false });
                    });
            },
            query.trim() === '' ? 0 : SEARCH_DELAY,
        );
        return () => {
            window.clearTimeout(timer);
            controller.abort();
        };
        // `searchState` is read through its serialized form, so a new object with the same values does not search again.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [open, optionsUrl, query, searchKey]);

    const results = useMemo(
        () => (optionsUrl ? (remote.state === 'idle' ? [] : remote.options) : filterOptions(options, query)),
        [optionsUrl, remote, options, query],
    );
    const loading = Boolean(optionsUrl) && remote.state === 'loading';
    const failed = remote.state === 'failed';
    const hasMore = optionsUrl ? remote.state !== 'idle' && remote.hasMore : false;
    const entries = results.length + (onCreate ? 1 : 0);
    const activeIndex = Math.min(active, Math.max(entries - 1, 0));
    const selectedKeys = new Set(value.map(String));

    const status = failed
        ? t('combobox.load_failed')
        : loading
          ? t('palette.searching')
          : results.length === 0
            ? t('combobox.no_results')
            : `${t('combobox.results', { count: results.length })}${hasMore ? t('combobox.more') : ''}`;

    function show() {
        if (!disabled) setOpen(true);
    }

    function close() {
        setOpen(false);
        setRemote({ state: 'idle' });
        setQuery('');
        setActive(0);
    }

    function choose(option: FieldOption) {
        setSeen((current) => ({ ...current, [String(option.value)]: option.label }));
        if (multiple) {
            const chosen = selectedKeys.has(String(option.value));
            onChange(chosen ? value.filter((item) => String(item) !== String(option.value)) : [...value, option.value]);
            setQuery('');
            input.current?.focus();
        } else {
            onChange([option.value]);
            close();
        }
    }

    function create() {
        close();
        onCreate?.();
    }

    function remove(item: OptionValue) {
        onChange(value.filter((other) => String(other) !== String(item)));
        input.current?.focus();
    }

    function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
        switch (event.key) {
            case 'ArrowDown':
                event.preventDefault();
                if (!open) show();
                else setActive(Math.min(activeIndex + 1, entries - 1));
                break;
            case 'ArrowUp':
                event.preventDefault();
                if (!open) show();
                else setActive(Math.max(activeIndex - 1, 0));
                break;
            case 'Enter':
                if (open) {
                    // Never submit the form from the popup; pick the highlighted option instead.
                    event.preventDefault();
                    const option = results[activeIndex];
                    if (option) choose(option);
                    else if (onCreate && activeIndex === results.length) create();
                }
                break;
            case 'Escape':
                if (open) {
                    event.preventDefault();
                    event.stopPropagation();
                    close();
                }
                break;
            case 'Backspace':
                if (multiple && query === '' && value.length > 0) onChange(value.slice(0, -1));
                break;
            case 'Tab':
                if (open) close();
                break;
        }
    }

    function onBlur(event: FocusEvent<HTMLDivElement>) {
        if (!root.current?.contains(event.relatedTarget)) {
            close();
            onFieldBlur?.();
        }
    }

    const selectedLabel = !multiple && value.length > 0 ? labelOf(value[0]) : '';
    const showClear = !multiple && !required && value.length > 0 && !disabled;
    const borderClass = invalid ? 'border-destructive' : 'border-input';

    return (
        <div ref={root} onBlur={onBlur} className="relative">
            <div className={`${box} ${borderClass} ${className}`} onClick={() => input.current?.focus()}>
                {multiple &&
                    value.map((item) => (
                        <span
                            key={String(item)}
                            className="inline-flex max-w-full items-center gap-1 rounded-md bg-secondary py-0.5 pe-1 ps-2 text-xs font-medium text-secondary-foreground"
                        >
                            <span className="truncate">{labelOf(item)}</span>
                            {!disabled && (
                                <button
                                    type="button"
                                    aria-label={t('field.remove_named', { title: labelOf(item) })}
                                    onClick={(event) => {
                                        event.stopPropagation();
                                        remove(item);
                                    }}
                                    className="inline-flex size-4 items-center justify-center rounded-sm text-muted-foreground hover:bg-foreground/10 hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring"
                                >
                                    <X className="size-3" aria-hidden />
                                </button>
                            )}
                        </span>
                    ))}
                <input
                    ref={input}
                    id={id}
                    type="text"
                    role="combobox"
                    aria-expanded={open}
                    aria-controls={listId}
                    aria-haspopup="listbox"
                    aria-autocomplete="list"
                    aria-activedescendant={open && activeIndex < entries ? optionId(activeIndex) : undefined}
                    aria-invalid={invalid ? true : undefined}
                    aria-describedby={describedBy}
                    aria-label={ariaLabel}
                    aria-required={required ? true : undefined}
                    disabled={disabled}
                    autoComplete="off"
                    value={open || multiple ? query : selectedLabel}
                    placeholder={
                        multiple && value.length > 0 ? undefined : open && selectedLabel ? selectedLabel : placeholder
                    }
                    onFocus={show}
                    onClick={show}
                    onChange={(event) => {
                        setQuery(event.target.value);
                        setActive(0);
                        show();
                    }}
                    onKeyDown={onKeyDown}
                    className="min-w-24 flex-1 bg-transparent py-0.5 text-sm outline-none placeholder:text-muted-foreground"
                />
                {showClear && (
                    <button
                        type="button"
                        aria-label={t('combobox.clear')}
                        onClick={(event) => {
                            event.stopPropagation();
                            onChange([]);
                            input.current?.focus();
                        }}
                        className="inline-flex size-5 items-center justify-center rounded-sm text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring"
                    >
                        <X className="size-3" aria-hidden />
                    </button>
                )}
                {!multiple && <ChevronDown className="size-4 shrink-0 text-muted-foreground opacity-50" aria-hidden />}
            </div>
            <div id={statusId} role="status" aria-live="polite" className="sr-only">
                {open ? status : ''}
            </div>
            {open && (
                <div className="absolute z-50 mt-1 w-full min-w-48 overflow-hidden rounded-md border bg-popover text-popover-foreground shadow-md">
                    <ul
                        id={listId}
                        role="listbox"
                        aria-multiselectable={multiple || undefined}
                        aria-label={ariaLabel}
                        className="max-h-60 overflow-auto p-1"
                    >
                        {results.map((option, index) => {
                            const selected = selectedKeys.has(String(option.value));
                            return (
                                <li
                                    key={String(option.value)}
                                    id={optionId(index)}
                                    role="option"
                                    aria-selected={selected}
                                    onMouseDown={(event) => event.preventDefault()}
                                    onMouseMove={() => setActive(index)}
                                    onClick={() => choose(option)}
                                    className={`flex cursor-default items-center justify-between gap-2 rounded-sm px-2 py-1.5 text-sm ${
                                        index === activeIndex ? 'bg-accent text-accent-foreground' : ''
                                    }`}
                                >
                                    <span className="truncate">{option.label}</span>
                                    {selected && <Check className="size-4 shrink-0" aria-hidden />}
                                </li>
                            );
                        })}
                        {onCreate && (
                            <li
                                id={optionId(results.length)}
                                role="option"
                                aria-selected={false}
                                onMouseDown={(event) => event.preventDefault()}
                                onMouseMove={() => setActive(results.length)}
                                onClick={create}
                                className={`flex cursor-default items-center gap-2 rounded-sm px-2 py-1.5 text-sm font-medium ${
                                    activeIndex === results.length ? 'bg-accent text-accent-foreground' : ''
                                }`}
                            >
                                <Plus className="size-4 shrink-0" aria-hidden />
                                <span className="truncate">{createLabel}</span>
                            </li>
                        )}
                    </ul>
                    {(loading || failed || results.length === 0 || hasMore) && (
                        <p className="border-t px-3 py-2 text-xs text-muted-foreground">
                            {failed
                                ? t('combobox.load_failed_retry')
                                : loading
                                  ? t('palette.searching')
                                  : results.length === 0
                                    ? t('combobox.no_results')
                                    : t('combobox.first_results')}
                        </p>
                    )}
                </div>
            )}
        </div>
    );
}
