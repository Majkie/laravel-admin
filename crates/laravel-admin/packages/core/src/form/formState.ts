import { isBoolean, isChoice, isMultiple } from '../helpers';
import type { Field, FieldOption } from '../types';

/** The body posted to a form's `stateUrl`. */
export interface LiveRequest {
    /** The current values of all fields. */
    state: Record<string, unknown>;
    /** What the changed fields held before they changed. */
    previous: Record<string, unknown>;
    /** The fields changed since the last answer. */
    changed: string[];
    /** The fields to validate. */
    validate: string[];
}

/** What the server changed about a field. */
export interface FieldPatch {
    options?: FieldOption[];
    hidden?: boolean;
    disabled?: boolean;
    /** The new text of a placeholder. */
    content?: string;
}

/** The answer to a `LiveRequest`: only what the server's closures produced. */
export interface LiveResponse {
    /** Values the server set, by field name. */
    state: Record<string, unknown>;
    /** Options and visibility of the fields that react to the change. */
    fields: Record<string, FieldPatch>;
    /** The first error of each validated field that failed. */
    errors: Record<string, string>;
    /** The fields that were validated, so the errors of those that passed are cleared. */
    validated: string[];
}

function cookie(name: string): string | null {
    if (typeof document === 'undefined') return null;
    const found = document.cookie.split('; ').find((entry) => entry.startsWith(`${name}=`));
    return found ? decodeURIComponent(found.slice(name.length + 1)) : null;
}

/** Headers that carry the CSRF token the server's `XSRF-TOKEN` cookie or `csrf-token` meta tag holds. */
export function csrfHeaders(): Record<string, string> {
    const token =
        cookie('XSRF-TOKEN') ??
        (typeof document === 'undefined'
            ? null
            : (document.querySelector('meta[name="csrf-token"]')?.getAttribute('content') ?? null));
    return {
        ...(token === null ? {} : { 'X-XSRF-TOKEN': token }),
        ...(socket === null ? {} : { 'X-Socket-ID': socket }),
    };
}

let socket: string | null = null;

export function setSocketId(id: string | null) {
    socket = id;
}

export function socketId(): string | null {
    return socket;
}

/** Posts a live request. Abort the signal to drop a stale request: the newest one wins. */
export async function postFormState(url: string, body: LiveRequest, signal?: AbortSignal): Promise<LiveResponse> {
    const response = await fetch(url, {
        method: 'POST',
        headers: {
            Accept: 'application/json',
            'Content-Type': 'application/json',
            'X-Requested-With': 'XMLHttpRequest',
            ...csrfHeaders(),
        },
        credentials: 'same-origin',
        body: JSON.stringify(body),
        signal,
    });
    if (!response.ok) throw new Error(`Could not update the form (${response.status}).`);
    const answer = (await response.json()) as Partial<LiveResponse>;
    return {
        state: answer.state ?? {},
        fields: answer.fields ?? {},
        errors: answer.errors ?? {},
        validated: answer.validated ?? [],
    };
}

/** The field with the server's patch applied: new options, hidden, disabled. */
export function patchField(field: Field, patch: FieldPatch | undefined): Field {
    if (patch === undefined) return field;
    return {
        ...field,
        hidden: patch.hidden ?? field.hidden,
        disabled: patch.disabled ?? field.disabled,
        props:
            patch.options === undefined && patch.content === undefined
                ? field.props
                : {
                      ...field.props,
                      ...(patch.options === undefined ? {} : { options: patch.options }),
                      ...(patch.content === undefined ? {} : { content: patch.content }),
                  },
    };
}

/** How long a live field waits after its last change before asking: text waits for a pause, controls do not. */
export function liveDelay(field: Field, value: unknown): number {
    if (field.live?.debounce !== undefined) return field.live.debounce;
    return typeof value === 'string' ? 300 : 0;
}

/**
 * The value to keep for a field the server set: a select's key keeps the option's own type, and a text
 * input never holds null.
 */
export function patchedValue(field: Field, value: unknown): unknown {
    if (value === null || value === undefined) {
        if (isMultiple(field)) return [];
        if (isBoolean(field)) return false;
        if (field.type === 'key-value') return {};
        if (field.type === 'repeater') return [];
        return isChoice(field) ? null : '';
    }
    return value;
}

/** The values a searchable select's options search carries: just the fields its scope depends on. */
export function dependencyState(field: Field, values: Record<string, unknown>): Record<string, unknown> | null {
    const names = field.props.dependsOn;
    if (!Array.isArray(names) || names.length === 0) return null;
    return Object.fromEntries(names.map((name) => [String(name), values[String(name)] ?? null]));
}
