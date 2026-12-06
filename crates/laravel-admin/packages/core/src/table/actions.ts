import { matchingQuery } from './selection';
import type { BadgeColor, MatchingQuery, Row, TableAction, TableData, TableSort } from '../types';

/** The icon names an action can use; the renderer draws each one. */
export const actionIcons = [
    'pencil',
    'trash',
    'check',
    'eye',
    'plus',
    'download',
    'archive',
    'send',
    'star',
    'refresh',
    'x',
] as const;

export type ActionIconName = (typeof actionIcons)[number];

export function actionIcon(name: string | null): ActionIconName | null {
    return actionIcons.find((icon) => icon === name) ?? null;
}

const colors: BadgeColor[] = ['gray', 'green', 'yellow', 'red', 'blue'];

export function actionColor(color: string): BadgeColor {
    return colors.find((known) => known === color) ?? 'gray';
}

/** Where an action posts to, or null when the table has no endpoint or the action is a link. */
export function actionEndpoint(table: Pick<TableData, 'actionsUrl'>, action: TableAction): string | null {
    if (action.link || !table.actionsUrl) return null;
    return `${table.actionsUrl.replace(/\/$/, '')}/${encodeURIComponent(action.name)}`;
}

/** Whether the action can be used: a link, or an action the table can post. */
export function actionUsable(table: Pick<TableData, 'actionsUrl'>, action: TableAction): boolean {
    return action.link || table.actionsUrl !== null;
}

/** Whether the action asks (confirmation or form) before it runs. */
export function actionNeedsDialog(action: TableAction): boolean {
    return action.confirmation !== null || action.form !== null;
}

export interface RowActionItem {
    action: TableAction;
    /** Link target for link actions. */
    url: string | null;
    /** What the action's form opens with for this row. */
    values?: Record<string, unknown>;
}

/** The usable actions of a row, in the order the server listed them. */
export function rowActionItems(table: TableData, row: Row): RowActionItem[] {
    return row.actions.flatMap(({ name, url, values }) => {
        const action = table.actions.find((candidate) => candidate.name === name);
        return action && actionUsable(table, action) ? [{ action, url, values }] : [];
    });
}

export function usableActions(table: TableData, actions: TableAction[]): TableAction[] {
    return actions.filter((action) => actionUsable(table, action));
}

/** Shows up to `max` actions inline; with more, the last ones move into an overflow menu. */
export function splitActions<T>(actions: T[], max = 3): { inline: T[]; overflow: T[] } {
    if (actions.length <= max) return { inline: actions, overflow: [] };
    return { inline: actions.slice(0, max - 1), overflow: actions.slice(max - 1) };
}

/**
 * The request body for an action: the targeted keys and the dialog's form values. With `matching`, the
 * action targets every row of the table's current search and filters instead of `keys`.
 */
export function actionPayload(
    keys: string[],
    data: Record<string, unknown> = {},
    matching?: MatchingQuery | null,
    context: ActionContext = {},
) {
    const base = matching ? { keys: [], data, matching } : { keys, data };
    return { ...base, ...context };
}

export interface ActionContext {
    sort?: string;
    query?: MatchingQuery;
}

export function sortValue(sort: TableSort | null): string | undefined {
    return sort ? `${sort.direction === 'desc' ? '-' : ''}${sort.column}` : undefined;
}

export function actionContext(table: TableData, keys: string[], matching: boolean): ActionContext {
    const sort = sortValue(table.sort);
    const header = keys.length === 0 && !matching && Array.isArray(table.filters);
    return {
        ...(sort === undefined ? {} : { sort }),
        ...(header ? { query: matchingQuery(table) } : {}),
    };
}

/** Where an editable column of the table saves a cell: its actions endpoint, as the action `column:{name}`. */
export function columnEndpoint(table: Pick<TableData, 'actionsUrl'>, column: string): string | null {
    return table.actionsUrl ? `${table.actionsUrl.replace(/\/$/, '')}/column:${encodeURIComponent(column)}` : null;
}
