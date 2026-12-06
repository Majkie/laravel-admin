import { useForm } from '@inertiajs/react';
import type { FormAction, FormSchema, FormSubject } from '@laravel-admin/core';
import { gridColumns, hasContainers, hasWizard, initialFormValues, layoutNodes, t } from '@laravel-admin/core';
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode, type SyntheticEvent } from 'react';
import Button, { ButtonLink } from '../Button';
import { publishForm, withdrawForm } from './bridge';
import FormLayout from './FormLayout';
import { FieldMarksContext, SyncNotice, type FieldMarks } from './marks';
import useLiveForm from './useLiveForm';
import useRecordSync from './useRecordSync';
import { cn } from '../../lib/utils';

type FormValues = Record<string, string | number | boolean | null | (string | number)[]>;

export interface SchemaFormProps {
    form: FormSchema;
    values?: Record<string, unknown>;
    action: FormAction;
    submitLabel?: string;
    cancelUrl?: string;
    /** Rendered at the far end of the action bar, e.g. a delete button. */
    extra?: ReactNode;
    resetOnSuccess?: boolean;
    subject?: FormSubject;
    version?: string;
    gone?: boolean;
}

const unmarked: Record<string, unknown> = {};

/**
 * Schema-driven form usable on any Inertia page; field types come from the `fields` registry.
 *
 * Fields can react to each other: conditions (`visibleWhen`, `disabledWhen`, `requiredWhen`) are evaluated
 * here as the user types, and fields marked `live` ask the schema's `stateUrl` for server-driven updates.
 */
export default function SchemaForm({
    form: schema,
    values,
    action,
    submitLabel = t('common.save'),
    cancelUrl,
    extra,
    resetOnSuccess,
    subject,
    version,
    gone,
}: SchemaFormProps) {
    // The schema is dynamic, so the form data is keyed by field name at runtime.
    const form = useForm<FormValues>(initialFormValues(schema.fields, values) as FormValues);
    const errors: Record<string, string | undefined> = form.errors;
    const { setData } = form;
    const setValue = useCallback(
        (name: string, value: unknown) => setData(name, value as FormValues[string]),
        [setData],
    );
    const live = useLiveForm({
        schema,
        values: form.data,
        setValue,
        setError: (name, message) => (message === undefined ? form.clearErrors(name) : form.setError(name, message)),
    });
    const sync = useRecordSync({ fields: schema.fields, values, version, data: form.data, setValue });
    const [suggested, setSuggested] = useState(unmarked);
    const latest = useRef({ data: form.data, suggested });
    latest.current = { data: form.data, suggested };
    const { change: liveChange } = live;

    const change = useCallback(
        (name: string, value: unknown) => {
            setSuggested((current) => {
                if (!(name in current)) return current;
                const { [name]: _settled, ...rest } = current;
                return rest;
            });
            liveChange(name, value);
        },
        [liveChange],
    );

    const apply = useCallback(
        (changes: Record<string, unknown>) => {
            const before = latest.current.data;
            setSuggested((current) => {
                const next = { ...current };
                for (const name of Object.keys(changes)) if (!(name in next)) next[name] = before[name];
                return next;
            });
            for (const [name, value] of Object.entries(changes)) liveChange(name, value);
        },
        [liveChange],
    );

    const revert = useCallback(
        (names: readonly string[]) => {
            const previous = latest.current.suggested;
            for (const name of names) if (name in previous) liveChange(name, previous[name]);
            setSuggested((current) =>
                Object.fromEntries(Object.entries(current).filter(([name]) => !names.includes(name))),
            );
        },
        [liveChange],
    );

    const suggestedNames = useMemo(() => new Set(Object.keys(suggested)), [suggested]);
    const marks = useMemo<FieldMarks>(
        () => ({
            updated: sync.updated,
            suggested: suggestedNames,
            conflicts: sync.conflicts,
            resolve: sync.resolve,
            revert,
        }),
        [sync.updated, sync.conflicts, sync.resolve, suggestedNames, revert],
    );

    const resource = subject?.resource;
    const recordKey = subject?.key ?? null;
    const target = useMemo(() => (resource === undefined ? null : { resource, key: recordKey }), [resource, recordKey]);
    const openFields = useMemo(
        () => live.fields.map((entry) => (entry.disabled ? { ...entry.field, disabled: true } : entry.field)),
        [live.fields],
    );
    useEffect(() => {
        if (target === null) return;
        publishForm({
            subject: target,
            fields: openFields,
            values: form.data,
            base: sync.base,
            suggested: suggestedNames,
            apply,
            revert,
        });
    }, [target, openFields, form.data, sync.base, suggestedNames, apply, revert]);
    useEffect(() => (target === null ? undefined : () => withdrawForm(target)), [target]);

    function submit(event: SyntheticEvent) {
        event.preventDefault();
        if (gone) return;
        // An answer to a live request must not land on top of a saving form.
        live.cancel();
        form.transform((data) => (version === undefined ? data : { ...data, _version: version }));
        form.submit(action.method, action.url, {
            onSuccess: () => {
                setSuggested(unmarked);
                if (resetOnSuccess) form.reset();
            },
        });
    }

    // Sections and tabs are cards of their own, and a multi-column form needs the room; a plain single column
    // keeps a readable width.
    const wide = hasContainers(layoutNodes(schema)) || gridColumns(schema.columns) > 1;
    const stepped = hasWizard(layoutNodes(schema));
    const cancel = cancelUrl && (
        <ButtonLink href={cancelUrl} variant="ghost">
            {t('common.cancel')}
        </ButtonLink>
    );
    const fields = (
        <FormLayout
            schema={schema}
            fields={live.fields}
            values={form.data}
            errors={errors}
            onChange={change}
            onBlur={live.blur}
            wizard={
                stepped
                    ? {
                          validate: live.validate,
                          busy: live.busy,
                          settle: live.settle,
                          submitLabel,
                          processing: form.processing,
                          cancel,
                      }
                    : undefined
            }
        />
    );
    const notice = target !== null && (
        <SyncNotice fields={schema.fields} marks={marks} stale={errors._version} deleted={gone} />
    );
    const layout =
        target === null ? (
            fields
        ) : (
            <FieldMarksContext value={marks}>
                <div className="flex flex-col gap-6">
                    {notice}
                    {fields}
                </div>
            </FieldMarksContext>
        );
    const actions = stepped ? (
        extra && <div className="ms-auto">{extra}</div>
    ) : (
        <>
            <Button type="submit" disabled={form.processing || gone}>
                {form.processing ? t('common.saving') : submitLabel}
            </Button>
            {cancel}
            {extra && <div className="ms-auto">{extra}</div>}
        </>
    );

    return hasContainers(layoutNodes(schema)) ? (
        <form onSubmit={submit} noValidate className="flex flex-col gap-6">
            {layout}
            {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
        </form>
    ) : (
        <form
            onSubmit={submit}
            noValidate
            className={cn('rounded-xl border bg-card text-card-foreground shadow-xs', !wide && 'max-w-3xl')}
        >
            <div className="p-5 sm:p-6">{layout}</div>
            <div className="flex flex-wrap items-center gap-2 rounded-b-xl border-t bg-muted/40 px-5 py-3 sm:px-6">
                {actions}
            </div>
        </form>
    );
}
