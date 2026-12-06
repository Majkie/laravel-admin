import type { Condition, Field } from '../types';

/** A value is blank when it is missing, null, an empty string or an empty list; `false` and `0` are filled. */
export function isBlank(value: unknown): boolean {
    return value === undefined || value === null || value === '' || (Array.isArray(value) && value.length === 0);
}

/** A scalar as text, the way the server writes it: `2` and `"2"` are equal, `true` and `"true"` too. */
function scalar(value: unknown): string | null {
    if (value === undefined || value === null) return '';
    if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean') return String(value);
    return null;
}

function same(left: unknown, right: unknown): boolean {
    const a = scalar(left);
    const b = scalar(right);
    return a !== null && b !== null && a === b;
}

function numeric(value: unknown): number | null {
    if (typeof value === 'number') return value;
    if (typeof value === 'string' && value.trim() !== '') {
        const parsed = Number(value);
        return Number.isNaN(parsed) ? null : parsed;
    }
    return null;
}

function order(actual: unknown, expected: unknown): number | null {
    const left = numeric(actual);
    const right = numeric(expected);
    if (left !== null && right !== null) return left === right ? 0 : left < right ? -1 : 1;
    const a = scalar(actual);
    const b = scalar(expected);
    if (a === null || b === null) return null;
    return a === b ? 0 : a < b ? -1 : 1;
}

/**
 * Evaluates a condition against a form's values. The server evaluates the same expressions the same way
 * (see `condition-cases.json`, which both implementations pass), so a field hidden here is ignored there.
 */
export function evaluateCondition(condition: Condition, values: Record<string, unknown>): boolean {
    switch (condition.op) {
        case 'eq':
            return same(values[condition.field], condition.value);
        case 'ne':
            return !same(values[condition.field], condition.value);
        case 'in': {
            const actual = values[condition.field];
            const matches = (item: unknown) => condition.values.some((wanted) => same(item, wanted));
            return Array.isArray(actual) ? actual.some(matches) : matches(actual);
        }
        case 'filled':
            return !isBlank(values[condition.field]);
        case 'blank':
            return isBlank(values[condition.field]);
        case 'contains': {
            const actual = values[condition.field];
            if (Array.isArray(actual)) return actual.some((item) => same(item, condition.value));
            const needle = scalar(condition.value);
            return typeof actual === 'string' && needle !== null && actual.includes(needle);
        }
        case 'gt':
        case 'gte':
        case 'lt':
        case 'lte': {
            const actual = values[condition.field];
            if (isBlank(actual)) return false;
            const compared = order(actual, condition.value);
            if (compared === null) return false;
            if (condition.op === 'gt') return compared > 0;
            if (condition.op === 'gte') return compared >= 0;
            return condition.op === 'lt' ? compared < 0 : compared <= 0;
        }
        case 'and':
            return condition.conditions.every((inner) => evaluateCondition(inner, values));
        case 'or':
            return condition.conditions.some((inner) => evaluateCondition(inner, values));
        case 'not':
            return !evaluateCondition(condition.condition, values);
    }
}

/** What a field is right now, given the form's values: shown, enabled, required. */
export interface FieldStatus {
    hidden: boolean;
    disabled: boolean;
    required: boolean;
}

export function fieldStatus(field: Field, values: Record<string, unknown>): FieldStatus {
    return {
        hidden:
            field.hidden === true || (field.visibleWhen !== undefined && !evaluateCondition(field.visibleWhen, values)),
        disabled:
            field.disabled === true ||
            (field.disabledWhen !== undefined && evaluateCondition(field.disabledWhen, values)),
        required: field.required || (field.requiredWhen !== undefined && evaluateCondition(field.requiredWhen, values)),
    };
}
