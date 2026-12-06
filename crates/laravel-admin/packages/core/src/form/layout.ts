import { evaluateCondition } from './condition';
import type { Condition, FormSchema, LayoutNode } from '../types';

/**
 * The layout of a form: the server's tree, with a node appended for each field it does not place, so a
 * field is never lost. Without a layout the fields follow one another.
 */
export function layoutNodes(schema: FormSchema): LayoutNode[] {
    const placed = new Set<string>();
    const walk = (nodes: LayoutNode[]) => {
        for (const node of nodes) {
            if (node.type === 'field' && node.name !== undefined) placed.add(node.name);
            walk(node.children ?? []);
            for (const tab of node.tabs ?? []) walk(tab.children);
            for (const step of node.steps ?? []) walk(step.children);
        }
    };
    const given = schema.layout ?? [];
    walk(given);
    const missing = schema.fields
        .filter((field) => !placed.has(field.name))
        .map((field): LayoutNode => ({ type: 'field', name: field.name }));
    return [...given, ...missing];
}

/** Whether the layout has anything but fields at its top level, such as sections or tabs. */
export function hasContainers(nodes: LayoutNode[]): boolean {
    return nodes.some((node) => node.type !== 'field');
}

export function hasWizard(nodes: LayoutNode[]): boolean {
    return nodes.some((node) => node.type === 'wizard');
}

/** Whether every top-level node is a container, so the form needs no card of its own around them. */
export function onlyContainers(nodes: LayoutNode[]): boolean {
    return nodes.length > 0 && nodes.every((node) => node.type !== 'field');
}

/** The names of the fields inside a node, at any depth. */
export function nodeFieldNames(node: LayoutNode): string[] {
    if (node.type === 'field') return node.name === undefined ? [] : [node.name];
    return [
        ...(node.children ?? []).flatMap(nodeFieldNames),
        ...(node.tabs ?? []).flatMap((tab) => tab.children.flatMap(nodeFieldNames)),
        ...(node.steps ?? []).flatMap((step) => step.children.flatMap(nodeFieldNames)),
    ];
}

/** Whether a container's own condition lets it show. Fields carry their parents' conditions themselves. */
export function containerVisible(condition: Condition | undefined, values: Record<string, unknown>): boolean {
    return condition === undefined || evaluateCondition(condition, values);
}

/** How many columns of a `columns`-wide grid something takes: at least one, at most the whole row. */
export function spanOf(span: number | 'full' | undefined, columns: number): number {
    if (span === 'full') return columns;
    if (typeof span !== 'number' || !Number.isFinite(span)) return 1;
    return Math.min(Math.max(1, Math.trunc(span)), columns);
}

/** The columns of a grid, from one to six. */
export function gridColumns(columns: number | undefined): number {
    return typeof columns === 'number' && Number.isFinite(columns) ? Math.min(Math.max(1, Math.trunc(columns)), 6) : 1;
}

/** The error of a field: its own, or the first of its nested paths (`tags.2`, `items.0.name`). */
export function fieldError(errors: Record<string, string | undefined>, name: string): string | undefined {
    if (errors[name]) return errors[name];
    const prefix = `${name}.`;
    return Object.entries(errors).find(([key, message]) => key.startsWith(prefix) && message)?.[1];
}

/** The errors under `prefix.`, keyed by the path after it: `items.0.name` becomes `0.name` for `items`. */
export function errorsWithin(
    errors: Record<string, string | undefined>,
    prefix: string,
): Record<string, string | undefined> {
    const start = `${prefix}.`;
    return Object.fromEntries(
        Object.entries(errors)
            .filter(([key]) => key.startsWith(start))
            .map(([key, message]) => [key.slice(start.length), message]),
    );
}
