import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { evaluateCondition, fieldStatus } from './condition';
import type { Condition, Field } from '../types';

interface Case {
    name: string;
    condition: Condition;
    values: Record<string, unknown>;
    expected: boolean;
}

// The cases the Rust evaluator passes too (crates/laravel-admin/tests/condition.rs).
const cases = JSON.parse(readFileSync(new URL('./condition-cases.json', import.meta.url), 'utf8')) as Case[];

describe('evaluateCondition', () => {
    it.each(cases)('$name', ({ condition, values, expected }) => {
        expect(evaluateCondition(condition, values)).toBe(expected);
    });
});

const field = (overrides: Partial<Field>): Field => ({
    type: 'text',
    name: 'reason',
    label: 'Reason',
    required: false,
    placeholder: null,
    helperText: null,
    props: {},
    ...overrides,
});

describe('fieldStatus', () => {
    const rejected: Condition = { op: 'eq', field: 'status', value: 'rejected' };

    it('shows, enables and requires by condition', () => {
        const reason = field({
            visibleWhen: rejected,
            requiredWhen: rejected,
            disabledWhen: { op: 'not', condition: rejected },
        });
        expect(fieldStatus(reason, { status: 'draft' })).toEqual({ hidden: true, disabled: true, required: false });
        expect(fieldStatus(reason, { status: 'rejected' })).toEqual({ hidden: false, disabled: false, required: true });
    });

    it('keeps what the server decided', () => {
        expect(fieldStatus(field({ hidden: true }), {}).hidden).toBe(true);
        expect(fieldStatus(field({ disabled: true }), {}).disabled).toBe(true);
        expect(fieldStatus(field({ required: true }), {}).required).toBe(true);
    });
});
