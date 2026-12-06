import { router } from '@inertiajs/react';
import type { MatchingQuery, TableAction, TableData } from '@laravel-admin/core';
import { actionContext, actionEndpoint, actionNeedsDialog, actionPayload } from '@laravel-admin/core';
import { useState, type ReactNode } from 'react';
import ActionModal from './ActionModal';

interface Pending {
    action: TableAction;
    keys: string[];
    /** Set when the action runs on every row that matches the table's search and filters. */
    matching: MatchingQuery | null;
    /** How many rows the action applies to, for the dialog. */
    count: number;
    bulk: boolean;
    values?: Record<string, unknown>;
    opener: HTMLElement | null;
}

/** What a finished action ran on. */
export interface ActionResult {
    /** True for a bulk action, which runs on the selection rather than on one row. */
    bulk: boolean;
    keys: string[];
}

/** The rows a bulk action runs on: the selected keys, or every match of the table's search and filters. */
export interface BulkTarget {
    keys: string[];
    matching: MatchingQuery | null;
    count: number;
}

export interface ActionRunner {
    /** Runs the action on `keys` (none for a header action), after its dialog when it has one. */
    request: (
        action: TableAction,
        keys: string[],
        opener?: HTMLElement | null,
        values?: Record<string, unknown>,
    ) => void;
    /** Runs a bulk action on the selection, after its dialog when it has one. */
    requestBulk: (action: TableAction, target: BulkTarget, opener?: HTMLElement | null) => void;
    processing: boolean;
    /** The open dialog, if any; render it once next to the table. */
    dialog: ReactNode;
}

/**
 * Posts actions to the table's endpoint with Inertia. The server redirects back with a toast; `only`
 * names the props to refresh afterwards, so the rest of the page keeps its state.
 */
export default function useActionRunner(
    table: TableData,
    options: { only?: string[]; onSuccess?: (result: ActionResult) => void } = {},
): ActionRunner {
    const [pending, setPending] = useState<Pending | null>(null);
    const [processing, setProcessing] = useState(false);
    const [errors, setErrors] = useState<Record<string, string | undefined>>({});

    function run(target: Omit<Pending, 'values' | 'opener'>, data: Record<string, unknown>) {
        const { action, keys, matching, bulk } = target;
        const endpoint = actionEndpoint(table, action);
        if (!endpoint) return;
        router.post(
            endpoint,
            actionPayload(keys, data, matching, actionContext(table, keys, matching !== null)) as unknown as Parameters<
                typeof router.post
            >[1],
            {
                only: options.only,
                preserveScroll: true,
                preserveState: true,
                onStart: () => {
                    setProcessing(true);
                    setErrors({});
                },
                onError: (received) => setErrors(received),
                onSuccess: () => {
                    setPending(null);
                    options.onSuccess?.({ bulk, keys });
                },
                onFinish: () => setProcessing(false),
            },
        );
    }

    function open(target: Pending) {
        if (actionNeedsDialog(target.action)) {
            setErrors({});
            setPending(target);
        } else {
            run(target, {});
        }
    }

    function request(
        action: TableAction,
        keys: string[],
        opener: HTMLElement | null = null,
        values?: Record<string, unknown>,
    ) {
        open({ action, keys, matching: null, count: keys.length, bulk: false, values, opener });
    }

    function requestBulk(
        action: TableAction,
        { keys, matching, count }: BulkTarget,
        opener: HTMLElement | null = null,
    ) {
        open({ action, keys, matching, count, bulk: true, opener });
    }

    const dialog = pending && (
        <ActionModal
            key={pending.action.name}
            action={pending.action}
            count={pending.count > 1 ? pending.count : undefined}
            values={pending.values}
            processing={processing}
            errors={errors}
            opener={pending.opener}
            onSubmit={(data) => run(pending, data)}
            onClose={() => setPending(null)}
        />
    );

    return { request, requestBulk, processing, dialog };
}
