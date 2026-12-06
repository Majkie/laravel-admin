import type { FormAction, FormSchema } from '@laravel-admin/core';

export interface AuthLinks {
    login: string;
    forgotPassword: string | null;
    register: string | null;
}

export interface AuthPageProps {
    title: string;
    form: FormSchema;
    values: Record<string, unknown>;
    action: FormAction;
    submitLabel: string;
    links: AuthLinks;
}
