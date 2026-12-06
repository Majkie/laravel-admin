import { initialFormValues, mergeFormValues, sameValue } from '@laravel-admin/core';
import type { Field, FieldConflict } from '@laravel-admin/core';
import { useCallback, useEffect, useRef, useState } from 'react';

export interface RecordSyncOptions {
    fields: Field[];
    values?: Record<string, unknown>;
    version?: string;
    data: Record<string, unknown>;
    setValue: (name: string, value: unknown) => void;
}

export interface RecordSync {
    version: string | undefined;
    base: Record<string, unknown>;
    conflicts: Record<string, FieldConflict>;
    updated: ReadonlySet<string>;
    resolve: (names: readonly string[], side: 'mine' | 'theirs') => void;
}

const FLASH = 4000;
const none: ReadonlySet<string> = new Set();

export default function useRecordSync({ fields, values, version, data, setValue }: RecordSyncOptions): RecordSync {
    const [base, setBase] = useState(() => initialFormValues(fields, values));
    const [conflicts, setConflicts] = useState<Record<string, FieldConflict>>({});
    const [updated, setUpdated] = useState(none);
    const seen = useRef(version);
    const latest = useRef({ fields, values, data, setValue, base, conflicts });
    latest.current = { fields, values, data, setValue, base, conflicts };

    useEffect(() => {
        if (version === undefined || version === seen.current) return;
        seen.current = version;
        const current = latest.current;
        const theirs = initialFormValues(current.fields, current.values);
        const merge = mergeFormValues(current.base, current.data, theirs);
        setBase(theirs);
        for (const name of merge.updated) current.setValue(name, merge.values[name]);
        setConflicts((previous) => {
            const next: Record<string, FieldConflict> = {};
            for (const [name, conflict] of Object.entries(previous)) {
                if (!sameValue(current.data[name], theirs[name])) next[name] = { ...conflict, theirs: theirs[name] };
            }
            for (const conflict of merge.conflicts) next[conflict.name] = conflict;
            return next;
        });
        if (merge.updated.length === 0) return;
        setUpdated(new Set(merge.updated));
    }, [version]);

    useEffect(() => {
        if (updated.size === 0) return;
        const timer = window.setTimeout(() => setUpdated(none), FLASH);
        return () => window.clearTimeout(timer);
    }, [updated]);

    const resolve = useCallback((names: readonly string[], side: 'mine' | 'theirs') => {
        const current = latest.current;
        if (side === 'theirs') {
            for (const name of names) {
                const conflict = current.conflicts[name];
                if (conflict) current.setValue(name, conflict.theirs);
            }
        }
        setConflicts((previous) =>
            Object.fromEntries(Object.entries(previous).filter(([name]) => !names.includes(name))),
        );
    }, []);

    return { version, base, conflicts, updated, resolve };
}
