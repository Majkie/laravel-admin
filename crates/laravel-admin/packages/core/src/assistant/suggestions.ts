import type { AssistantEditsView, AssistantFormContext } from './assistant';
import { patchedValue } from '../form/formState';
import { fieldOptions, isChoice, isMultiple, optionValue, scalarString } from '../helpers';
import { changedFields, fieldValueText, sameValue } from '../form/merge';
import type { Field } from '../types';

const PRIVATE_TYPES = new Set(['hidden', 'file-upload', 'image-upload', 'placeholder']);
const MAX_FIELDS = 60;
const MAX_TEXT = 2000;

export interface FormSubject {
    resource: string;
    key: string | null;
}

export function isShareable(field: Field): boolean {
    return !PRIVATE_TYPES.has(field.type) && field.props.secret !== true;
}

function clipped(value: unknown): unknown {
    return typeof value === 'string' && value.length > MAX_TEXT ? `${value.slice(0, MAX_TEXT)}…` : value;
}

export function assistantFormContext(
    fields: Field[],
    values: Record<string, unknown>,
    base: Record<string, unknown>,
): AssistantFormContext | null {
    const shared = fields.filter((field) => isShareable(field) && field.name in values).slice(0, MAX_FIELDS);
    if (shared.length === 0) return null;
    const names = new Set(shared.map((field) => field.name));
    return {
        values: Object.fromEntries(shared.map((field) => [field.name, clipped(values[field.name])])),
        dirty: changedFields(base, values).filter((name) => names.has(name)),
    };
}

export function suggestsFor(view: AssistantEditsView, subject: FormSubject | null): boolean {
    return subject !== null && subject.resource === view.resource && (subject.key ?? null) === (view.key ?? null);
}

export function suggestedValue(field: Field, value: unknown): unknown {
    if (isMultiple(field) && Array.isArray(value)) {
        return value.map((item) => optionValue(field, scalarString(item)) ?? item);
    }
    if (isChoice(field) && value !== null && value !== undefined) {
        return optionValue(field, scalarString(value)) ?? value;
    }
    return patchedValue(field, value);
}

export interface SuggestedChange {
    name: string;
    label: string;
    value: unknown;
    from: string;
    to: string;
    applicable: boolean;
    unchanged: boolean;
    drifted: boolean;
}

export function suggestedChanges(
    view: AssistantEditsView,
    fields: Field[],
    current: Record<string, unknown>,
    baseline: Record<string, unknown> | null,
): SuggestedChange[] {
    return view.changes.map((change) => {
        const field = fields.find((candidate) => candidate.name === change.name);
        const applicable = field !== undefined && isShareable(field) && field.disabled !== true;
        const value = field ? suggestedValue(field, change.value) : change.value;
        const resolved = fieldValueText(field, value);
        const remote =
            field !== undefined &&
            (isChoice(field) || isMultiple(field)) &&
            !fieldOptions(field).some((option) =>
                [value].flat().some((item) => scalarString(item) === scalarString(option.value)),
            );
        return {
            name: change.name,
            label: field?.label ?? change.label,
            value,
            from: fieldValueText(field, current[change.name]),
            to: remote && change.display ? change.display : resolved,
            applicable,
            unchanged: applicable && sameValue(current[change.name], value),
            drifted:
                baseline !== null && change.name in baseline && !sameValue(baseline[change.name], current[change.name]),
        };
    });
}

export function pickBaseline(view: AssistantEditsView, current: Record<string, unknown>): Record<string, unknown> {
    return Object.fromEntries(
        view.changes.filter((change) => change.name in current).map((change) => [change.name, current[change.name]]),
    );
}
