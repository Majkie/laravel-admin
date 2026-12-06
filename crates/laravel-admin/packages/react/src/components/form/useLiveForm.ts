import type { Field, FieldPatch, FormSchema, LiveResponse } from '@laravel-admin/core';
import { fieldStatus, liveDelay, patchField, patchedValue, postFormState, requiredErrors } from '@laravel-admin/core';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

export interface LiveFormOptions {
    schema: FormSchema;
    /** The form's current values, by field name. */
    values: Record<string, unknown>;
    /** Sets a value without counting it as the user's edit, such as one the server computed. */
    setValue: (name: string, value: unknown) => void;
    /** Sets or, with no message, clears the error of a field. */
    setError: (name: string, message?: string) => void;
}

/** What a field is right now: the schema's field with the server's patches, and its status. */
export interface FormField {
    field: Field;
    disabled: boolean;
    pending: boolean;
}

export interface LiveForm {
    /** The fields that are shown, with conditions and the server's patches applied. */
    fields: FormField[];
    /** The user changed `name` to `value`. Sets it, and asks the server when the field is live. */
    change: (name: string, value: unknown) => void;
    /** The user left `name`. Asks the server when the field is live on blur and was changed. */
    blur: (name: string) => void;
    /** Drops any pending or running request, such as before submitting. */
    cancel: () => void;
    validate: (names: string[]) => Promise<Record<string, string>>;
    /** True while a live update is waiting to be sent or is on its way. */
    busy: boolean;
    /** Resolves once every live update the user caused has been answered. */
    settle: () => Promise<void>;
}

/**
 * The reactive half of a form: evaluates conditions as the user types, and asks the schema's `stateUrl`
 * about live fields.
 *
 * Requests are debounced and the newest wins: starting one aborts the previous, and the new request carries
 * every change the aborted one would have reported, so none is lost. The server's answer never overwrites a
 * field the user edited after the request left, so nothing is clobbered while someone types.
 */
export default function useLiveForm({ schema, values, setValue, setError }: LiveFormOptions): LiveForm {
    const [patches, setPatches] = useState<Record<string, FieldPatch>>({});
    const [pending, setPending] = useState<string[]>([]);
    const [busy, setBusy] = useState(false);

    // The latest of everything, so timers and responses never act on a stale render.
    const latest = useRef({ schema, values, setValue, setError });
    useEffect(() => {
        latest.current = { schema, values, setValue, setError };
    });
    // Values the user changed in this tick, which the next render has not caught up with yet.
    const edited = useRef<Record<string, unknown>>({});

    const versions = useRef<Record<string, number>>({});
    const previous = useRef<Record<string, unknown>>({});
    const changed = useRef<Set<string>>(new Set());
    const validate = useRef<Set<string>>(new Set());
    // Fields live on blur that the user changed and has not left yet.
    const unblurred = useRef<Set<string>>(new Set());
    const timer = useRef<number | null>(null);
    const controller = useRef<AbortController | null>(null);
    const flight = useRef<Promise<void> | null>(null);
    const refreshBusy = useCallback(() => {
        setBusy(timer.current !== null || controller.current !== null);
    }, []);

    const cancel = useCallback(() => {
        if (timer.current !== null) window.clearTimeout(timer.current);
        timer.current = null;
        controller.current?.abort();
        controller.current = null;
        setPending([]);
        setBusy(false);
    }, []);
    useEffect(() => cancel, [cancel]);

    const send = useCallback(async () => {
        timer.current = null;
        const { schema: current, values: now, setValue: set, setError: report } = latest.current;
        const url = current.stateUrl;
        if (!url || (changed.current.size === 0 && validate.current.size === 0)) {
            refreshBusy();
            return;
        }

        const sentChanged = [...changed.current];
        const sentValidate = [...validate.current];
        const sentVersions = { ...versions.current };
        const state = { ...now, ...edited.current };
        controller.current?.abort();
        const request = new AbortController();
        controller.current = request;
        setPending(sentValidate);

        let answer: LiveResponse;
        try {
            answer = await postFormState(
                url,
                { state, previous: { ...previous.current }, changed: sentChanged, validate: sentValidate },
                request.signal,
            );
        } catch {
            // A newer request replaced this one, or the server could not be asked: the changes stay queued
            // for the next request, and the form still validates fully on submit.
            if (controller.current === request) {
                controller.current = null;
                setPending([]);
                refreshBusy();
            }
            return;
        }
        controller.current = null;
        setPending([]);
        refreshBusy();
        const untouched = (name: string) => (versions.current[name] ?? 0) === (sentVersions[name] ?? 0);
        for (const name of sentChanged) {
            if (!untouched(name)) continue;
            changed.current.delete(name);
            delete previous.current[name];
        }
        for (const name of sentValidate) if (untouched(name)) validate.current.delete(name);

        for (const [name, value] of Object.entries(answer.state)) {
            const field = current.fields.find((candidate) => candidate.name === name);
            if (field && untouched(name)) {
                const next = patchedValue(field, value);
                delete edited.current[name];
                set(name, next);
                report(name, undefined);
            }
        }
        if (Object.keys(answer.fields).length > 0) {
            setPatches((existing) => ({ ...existing, ...answer.fields }));
        }
        for (const name of answer.validated) {
            if (untouched(name)) report(name, answer.errors[name]);
        }
    }, [refreshBusy]);

    const start = useCallback(() => {
        const running = send().finally(() => {
            if (flight.current === running) flight.current = null;
        });
        flight.current = running;
        return running;
    }, [send]);

    const schedule = useCallback(
        (delay: number) => {
            if (timer.current !== null) window.clearTimeout(timer.current);
            timer.current = window.setTimeout(() => void start(), delay);
            setBusy(true);
        },
        [start],
    );

    const settle = useCallback(async () => {
        while (timer.current !== null || flight.current !== null) {
            if (timer.current !== null) {
                window.clearTimeout(timer.current);
                void start();
            }
            await flight.current;
        }
    }, [start]);

    const change = useCallback(
        (name: string, value: unknown) => {
            const { schema: current, values: now, setValue: set, setError: report } = latest.current;
            const field = current.fields.find((candidate) => candidate.name === name);
            const before = name in edited.current ? edited.current[name] : now[name];
            edited.current[name] = value;
            versions.current[name] = (versions.current[name] ?? 0) + 1;
            set(name, value);
            const live = field?.live;
            if (!field || !live || !current.stateUrl) return;
            if (!(name in previous.current)) previous.current[name] = before;
            // The error belongs to the old value, and the server will check the new one.
            if (live.validate) report(name, undefined);
            if (live.on === 'change') {
                changed.current.add(name);
                if (live.validate) validate.current.add(name);
                schedule(liveDelay(field, value));
            } else {
                unblurred.current.add(name);
            }
        },
        [schedule],
    );

    const blur = useCallback(
        (name: string) => {
            const { schema: current } = latest.current;
            const live = current.fields.find((candidate) => candidate.name === name)?.live;
            if (!live || live.on !== 'blur' || !current.stateUrl || !unblurred.current.delete(name)) return;
            changed.current.add(name);
            if (live.validate) validate.current.add(name);
            schedule(0);
        },
        [schedule],
    );

    const validateNow = useCallback(async (names: string[]) => {
        const { schema: current, values: now, setError: report } = latest.current;
        const state = { ...now, ...edited.current };
        const url = current.stateUrl;
        const answer = url
            ? await postFormState(url, { state, previous: {}, changed: [], validate: names })
            : { errors: requiredErrors(current.fields, names, state), validated: names };
        for (const name of answer.validated) if (!(name in answer.errors)) report(name, undefined);
        for (const [name, message] of Object.entries(answer.errors)) report(name, message);
        return answer.errors;
    }, []);

    // Once the render has caught up with an edit, the form's own values are the truth again.
    useEffect(() => {
        for (const [name, value] of Object.entries(edited.current)) {
            if (values[name] === value) delete edited.current[name];
        }
    }, [values]);

    const fields = useMemo(
        () =>
            schema.fields.flatMap((raw) => {
                const patched = patchField(raw, patches[raw.name]);
                const status = fieldStatus(patched, values);
                if (status.hidden) return [];
                const field =
                    status.required === patched.required ? patched : { ...patched, required: status.required };
                return [{ field, disabled: status.disabled, pending: pending.includes(raw.name) }];
            }),
        [schema, patches, values, pending],
    );

    return { fields, change, blur, cancel, validate: validateNow, busy, settle };
}
