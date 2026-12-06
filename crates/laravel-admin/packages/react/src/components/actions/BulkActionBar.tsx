import type { Row, TableAction, TableData, TableSelection } from '@laravel-admin/core';
import {
    activeMatching,
    bulkAvailability,
    canSelectAllMatching,
    matchingQuery,
    matchingTotal,
    selectedCount,
    skippedHint,
    t,
    usableActions,
} from '@laravel-admin/core';
import Button from '../Button';
import ActionButton from './ActionButton';
import type { ActionRunner } from './useActionRunner';

export interface BulkActionBarProps {
    table: TableData;
    selection: TableSelection;
    /** The rows of the current page, to offer "Select all N matching" when they are all selected. */
    rows: Row[];
    runner: ActionRunner;
    onClear: () => void;
    onSelectAllMatching: () => void;
}

/**
 * Shown while rows are selected: how many (across pages), the bulk actions that run on them, and for an
 * action that does not apply to every selected row, how many it will skip.
 */
export default function BulkActionBar({
    table,
    selection,
    rows,
    runner,
    onClear,
    onSelectAllMatching,
}: BulkActionBarProps) {
    const actions: TableAction[] = usableActions(table, table.bulkActions);
    const count = selectedCount(selection, table);
    const matching = activeMatching(selection, table);
    const available = bulkAvailability(selection, table, actions);
    const hints = available.flatMap((entry) => {
        const hint = skippedHint(entry);
        return hint ? [{ name: entry.action.name, label: entry.action.label, hint, none: entry.eligible === 0 }] : [];
    });

    return (
        <div role="region" aria-label={t('bulk.region')} className="flex flex-col gap-1">
            <div className="flex flex-wrap items-center gap-1 rounded-lg border bg-muted/60 py-1 pe-1 ps-3">
                <p className="me-2 text-sm font-medium tabular-nums" aria-live="polite">
                    {matching ? t('bulk.all_matching_selected', { count }) : t('bulk.selected', { count })}
                </p>
                {canSelectAllMatching(selection, table, rows) && (
                    <Button variant="ghost" size="sm" onClick={onSelectAllMatching}>
                        {t('bulk.select_all_matching', { count: matchingTotal(table) })}
                    </Button>
                )}
                {available.map((entry) => {
                    const hint = skippedHint(entry);
                    return (
                        <span key={entry.action.name} title={hint ?? undefined}>
                            <ActionButton
                                action={entry.action}
                                disabled={entry.eligible === 0 || runner.processing}
                                onRun={(opener) =>
                                    runner.requestBulk(
                                        entry.action,
                                        {
                                            keys: matching ? [] : [...selection.rows.keys()],
                                            matching: matching ? matchingQuery(table) : null,
                                            count,
                                        },
                                        opener,
                                    )
                                }
                            />
                        </span>
                    );
                })}
                <Button variant="ghost" size="sm" className="ms-auto text-muted-foreground" onClick={onClear}>
                    {t('bulk.clear')}
                </Button>
            </div>
            {hints.length > 0 && (
                <ul className="px-3 text-xs text-muted-foreground">
                    {hints.map(({ name, label, hint, none }) => (
                        <li key={name}>
                            {label}: {none ? t('bulk.none_can_use', { count }) : hint}
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
}
