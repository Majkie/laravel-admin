import type { FormAction, FormSchema } from '@laravel-admin/react';
import { SchemaForm } from '@laravel-admin/react';

interface Props {
    form: FormSchema;
    values: Record<string, unknown>;
    action: FormAction;
}

export default function Create({ form, values, action }: Props) {
    return (
        <div className="min-h-screen bg-admin-bg font-sans text-admin-text">
            <main className="mx-auto max-w-2xl px-4 py-8 sm:px-8">
                <h1 className="mb-6 text-xl font-semibold tracking-tight">New post</h1>
                <SchemaForm form={form} values={values} action={action} submitLabel="Create post" cancelUrl="/posts" />
            </main>
        </div>
    );
}
