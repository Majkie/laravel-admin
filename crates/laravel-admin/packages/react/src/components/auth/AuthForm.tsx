import { useForm } from '@inertiajs/react';
import type { FormAction, FormSchema } from '@laravel-admin/core';
import { initialFormValues, t } from '@laravel-admin/core';
import { useEffect, useRef, type SyntheticEvent } from 'react';
import { fields as fieldRegistry } from '../../registries';
import Button from '../Button';

type FormValues = Record<string, string | boolean | null>;

export interface AuthFormProps {
    form: FormSchema;
    values?: Record<string, unknown>;
    action: FormAction;
    submitLabel: string;
}

export default function AuthForm({ form: schema, values, action, submitLabel }: AuthFormProps) {
    const form = useForm<FormValues>(initialFormValues(schema.fields, values) as FormValues);
    const element = useRef<HTMLFormElement>(null);
    const errors: Record<string, string | undefined> = form.errors;

    useEffect(() => {
        const name = schema.fields.find((field) => field.props.autofocus === true)?.name;
        if (name) element.current?.querySelector<HTMLElement>(`[name="${name}"]`)?.focus();
    }, [schema.fields]);

    function submit(event: SyntheticEvent) {
        event.preventDefault();
        form.submit(action.method, action.url, {
            onError: (failed) => {
                const secrets = schema.fields.filter((field) => field.props.secret === true).map((field) => field.name);
                form.setData((data) => ({ ...data, ...Object.fromEntries(secrets.map((name) => [name, ''])) }));
                const first =
                    schema.fields.find((field) => failed[field.name]) ??
                    schema.fields.find((field) => field.props.secret === true);
                requestAnimationFrame(() =>
                    element.current?.querySelector<HTMLElement>(`[name="${first?.name}"]`)?.focus(),
                );
            },
        });
    }

    return (
        <form ref={element} onSubmit={submit} noValidate className="flex flex-col gap-4">
            {schema.fields.map((field) => {
                const Component = fieldRegistry.get(field.type);
                return (
                    <Component
                        key={field.name}
                        field={field}
                        value={form.data[field.name]}
                        error={errors[field.name]}
                        onChange={(value) => form.setData(field.name, value as FormValues[string])}
                    />
                );
            })}
            <Button type="submit" disabled={form.processing} className="w-full">
                {form.processing ? t('common.please_wait') : submitLabel}
            </Button>
        </form>
    );
}
