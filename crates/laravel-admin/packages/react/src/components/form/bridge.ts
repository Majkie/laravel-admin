import { pickBaseline, suggestsFor } from '@laravel-admin/core';
import type { AssistantEditsView, Field, FormSubject } from '@laravel-admin/core';
import { useSyncExternalStore } from 'react';

export interface OpenForm {
    subject: FormSubject;
    fields: Field[];
    values: Record<string, unknown>;
    base: Record<string, unknown>;
    suggested: ReadonlySet<string>;
    apply: (changes: Record<string, unknown>) => void;
    revert: (names: readonly string[]) => void;
}

let open: OpenForm | null = null;
const listeners = new Set<() => void>();
const baselines = new Map<string, Record<string, unknown>>();
const MAX_BASELINES = 50;

function subscribe(listener: () => void) {
    listeners.add(listener);
    return () => listeners.delete(listener);
}

export function publishForm(form: OpenForm) {
    open = form;
    for (const listener of listeners) listener();
}

export function withdrawForm(subject: FormSubject) {
    if (open?.subject !== subject) return;
    open = null;
    for (const listener of listeners) listener();
}

export function openForm(): OpenForm | null {
    return open;
}

export function useOpenForm(): OpenForm | null {
    return useSyncExternalStore(
        subscribe,
        () => open,
        () => null,
    );
}

export function rememberBaseline(call: string, view: AssistantEditsView) {
    if (baselines.has(call) || open === null || !suggestsFor(view, open.subject)) return;
    if (baselines.size >= MAX_BASELINES) baselines.delete(baselines.keys().next().value as string);
    baselines.set(call, pickBaseline(view, open.values));
}

export function baselineOf(call: string): Record<string, unknown> | null {
    return baselines.get(call) ?? null;
}
