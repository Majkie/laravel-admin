import { t } from '../i18n';
import { csrfHeaders } from './formState';
import type { CreateOptionConfig, Field, FieldOption } from '../types';

export function createOptionOf(field: Field): CreateOptionConfig | null {
    const config = field.props.createOption as Partial<CreateOptionConfig> | undefined;
    return config && typeof config.url === 'string' && config.form ? (config as CreateOptionConfig) : null;
}

export class CreateOptionError extends Error {
    constructor(
        message: string,
        readonly errors: Record<string, string> = {},
    ) {
        super(message);
    }
}

export function firstMessages(errors: unknown): Record<string, string> {
    if (typeof errors !== 'object' || errors === null) return {};
    const messages: Record<string, string> = {};
    for (const [name, value] of Object.entries(errors)) {
        const message = Array.isArray(value) ? value[0] : value;
        if (typeof message === 'string') messages[name] = message;
    }
    return messages;
}

export async function postCreateOption(
    url: string,
    data: Record<string, unknown>,
    signal?: AbortSignal,
): Promise<FieldOption> {
    const response = await fetch(url, {
        method: 'POST',
        headers: {
            Accept: 'application/json',
            'Content-Type': 'application/json',
            'X-Requested-With': 'XMLHttpRequest',
            ...csrfHeaders(),
        },
        credentials: 'same-origin',
        body: JSON.stringify(data),
        signal,
    });
    if (response.status === 422) {
        const body = (await response.json().catch(() => ({}))) as {
            errors?: unknown;
            message?: string;
        };
        throw new CreateOptionError(
            body.message ?? t('create_option.check', {}, 'Check the form and try again.'),
            firstMessages(body.errors),
        );
    }
    if (response.status === 403)
        throw new CreateOptionError(t('create_option.forbidden', {}, 'You are not allowed to create this.'));
    if (!response.ok) throw new CreateOptionError(`Could not create it (${response.status}).`);
    const body = (await response.json()) as { option?: FieldOption };
    if (!body.option) throw new CreateOptionError(t('create_option.failed', {}, 'Could not create it.'));
    return body.option;
}
