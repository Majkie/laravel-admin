import type { QueryField } from '../types';

export interface QueryConstraint {
    field: string;
    operator: string;
    value?: string | number | null;
}

export interface QueryGroup {
    op: 'and' | 'or';
    items: QueryNode[];
}

export type QueryNode = QueryGroup | QueryConstraint;

export function isGroup(node: QueryNode): node is QueryGroup {
    return 'items' in node;
}

export const emptyQuery: QueryGroup = { op: 'and', items: [] };

/** Reads the filter's value, which the server normalizes; anything else is an empty query. */
export function parseQuery(value: string | null): QueryGroup {
    if (value === null || value === '') return emptyQuery;
    try {
        const parsed: unknown = JSON.parse(value);
        return isQueryGroup(parsed) ? parsed : emptyQuery;
    } catch {
        return emptyQuery;
    }
}

function isQueryGroup(value: unknown): value is QueryGroup {
    return (
        typeof value === 'object' && value !== null && 'items' in value && Array.isArray((value as QueryGroup).items)
    );
}

/** A new constraint for `field`: its first operator, with the first option of a select. */
export function newConstraint(field: QueryField): QueryConstraint {
    const operator = field.operators[0];
    const value = operator?.takesValue ? (field.options?.[0]?.value ?? '') : undefined;
    return value === undefined
        ? { field: field.name, operator: operator?.value ?? '' }
        : { field: field.name, operator: operator.value, value };
}

/** Changes the operator, dropping the value when the new operator takes none. */
export function withOperator(constraint: QueryConstraint, field: QueryField, operator: string): QueryConstraint {
    const takesValue = field.operators.find((candidate) => candidate.value === operator)?.takesValue ?? false;
    if (!takesValue) return { field: constraint.field, operator };
    return { ...constraint, operator, value: constraint.value ?? field.options?.[0]?.value ?? '' };
}

export type QueryPath = readonly number[];

function mapGroup(root: QueryGroup, path: QueryPath, change: (group: QueryGroup) => QueryGroup): QueryGroup {
    if (path.length === 0) return change(root);
    const [head, ...rest] = path;
    return {
        ...root,
        items: root.items.map((item, index) => (index === head && isGroup(item) ? mapGroup(item, rest, change) : item)),
    };
}

export function addNode(root: QueryGroup, path: QueryPath, node: QueryNode): QueryGroup {
    return mapGroup(root, path, (group) => ({ ...group, items: [...group.items, node] }));
}

export function removeNode(root: QueryGroup, path: QueryPath): QueryGroup {
    const parent = path.slice(0, -1);
    const index = path[path.length - 1];
    if (index === undefined) return root;
    return mapGroup(root, parent, (group) => ({ ...group, items: group.items.filter((_, at) => at !== index) }));
}

export function replaceNode(root: QueryGroup, path: QueryPath, node: QueryNode): QueryGroup {
    const parent = path.slice(0, -1);
    const index = path[path.length - 1];
    if (index === undefined) return isGroup(node) ? node : root;
    return mapGroup(root, parent, (group) => ({
        ...group,
        items: group.items.map((item, at) => (at === index ? node : item)),
    }));
}

export function setOp(root: QueryGroup, path: QueryPath, op: 'and' | 'or'): QueryGroup {
    return mapGroup(root, path, (group) => ({ ...group, op }));
}

/** How many constraints the query holds, in every group. */
export function countConstraints(group: QueryGroup): number {
    return group.items.reduce((count, item) => count + (isGroup(item) ? countConstraints(item) : 1), 0);
}

function complete(constraint: QueryConstraint, fields: QueryField[]): boolean {
    const field = fields.find((candidate) => candidate.name === constraint.field);
    const operator = field?.operators.find((candidate) => candidate.value === constraint.operator);
    if (!field || !operator) return false;
    return (
        !operator.takesValue ||
        (constraint.value !== undefined && constraint.value !== null && String(constraint.value).trim() !== '')
    );
}

function prune(group: QueryGroup, fields: QueryField[]): QueryGroup | null {
    const items = group.items.flatMap((item): QueryNode[] => {
        if (isGroup(item)) {
            const kept = prune(item, fields);
            return kept ? [kept] : [];
        }
        return complete(item, fields) ? [item] : [];
    });
    return items.length === 0 ? null : { op: group.op, items };
}

/** The filter's query value: the complete constraints only, or null when none are. */
export function serializeQuery(group: QueryGroup, fields: QueryField[]): string | null {
    const kept = prune(group, fields);
    return kept === null ? null : JSON.stringify(kept);
}

/** A sentence for the filter button, such as `Title contains "rust" and 2 more`. */
export function describeQuery(group: QueryGroup, fields: QueryField[]): string {
    const total = countConstraints(group);
    const first = firstConstraint(group);
    if (first === null) return '';
    const field = fields.find((candidate) => candidate.name === first.field);
    const operator = field?.operators.find((candidate) => candidate.value === first.operator);
    const value = operator?.takesValue ? ` ${valueLabel(first, field)}` : '';
    const head = `${field?.label ?? first.field} ${operator?.label ?? first.operator}${value}`;
    return total > 1 ? `${head} and ${total - 1} more` : head;
}

function valueLabel(constraint: QueryConstraint, field: QueryField | undefined): string {
    const option = field?.options?.find((candidate) => String(candidate.value) === String(constraint.value));
    return option?.label ?? String(constraint.value ?? '');
}

function firstConstraint(group: QueryGroup): QueryConstraint | null {
    for (const item of group.items) {
        const found = isGroup(item) ? firstConstraint(item) : item;
        if (found) return found;
    }
    return null;
}
