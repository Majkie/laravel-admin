import type { Row, TableData } from '@laravel-admin/core';
import { rowActionItems, splitActions } from '@laravel-admin/core';
import ActionButton from './ActionButton';
import ActionMenu from './ActionMenu';
import type { ActionRunner } from './useActionRunner';

export interface RowActionsProps {
    table: TableData;
    row: Row;
    runner: ActionRunner;
    /** Most actions shown as buttons; with more, the rest go in a menu. Defaults to 2. */
    inlineMax?: number;
}

/** The actions visible for one row: buttons, with the overflow in a menu. */
export default function RowActions({ table, row, runner, inlineMax = 2 }: RowActionsProps) {
    const { inline, overflow } = splitActions(rowActionItems(table, row), inlineMax);

    return (
        <div className="flex items-center justify-end gap-0.5">
            {inline.map(({ action, url, values }) => (
                <ActionButton
                    key={action.name}
                    action={action}
                    url={url}
                    compact
                    onRun={(opener) => runner.request(action, [row.key], opener, values)}
                />
            ))}
            {overflow.length > 0 && (
                <ActionMenu
                    items={overflow}
                    onRun={(action, opener, values) => runner.request(action, [row.key], opener, values)}
                />
            )}
        </div>
    );
}
