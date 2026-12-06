import { containerVisible, fieldError, gridColumns, nodeFieldNames } from './layout';
import { fieldStatus, isBlank } from './condition';
import type { Field, LayoutNode } from '../types';

export interface WizardStep {
    key: string;
    label: string;
    description?: string;
    icon?: string;
    fieldNames: string[];
    node: LayoutNode;
    visible: LayoutNode['visibleWhen'];
}

export const DEFAULT_STEP_PARAM = 'step';

export function stepParam(node: LayoutNode): string {
    return node.queryParam ?? DEFAULT_STEP_PARAM;
}

export function wizardSteps(node: LayoutNode): WizardStep[] {
    return (node.steps ?? []).map((step) => ({
        key: step.key,
        label: step.label,
        description: step.description,
        icon: step.icon,
        visible: step.visibleWhen,
        fieldNames: step.children.flatMap(nodeFieldNames),
        node: {
            type: 'grid',
            columns: gridColumns(step.columns),
            children: step.children,
        },
    }));
}

export function visibleSteps(steps: WizardStep[], values: Record<string, unknown>, shown: Set<string>): WizardStep[] {
    return steps.filter(
        (step) => containerVisible(step.visible, values) && step.fieldNames.some((name) => shown.has(name)),
    );
}

export function initialStep(node: LayoutNode, steps: WizardStep[], search: string): string | undefined {
    if (steps.length === 0) return undefined;
    const asked = new URLSearchParams(search).get(stepParam(node));
    const named = steps.find((step) => step.key === asked);
    if (named) return named.key;
    const index = Math.trunc(node.startOn ?? 1) - 1;
    return steps[Math.min(Math.max(index, 0), steps.length - 1)].key;
}

export function currentStep(steps: WizardStep[], all: WizardStep[], key: string | undefined): WizardStep | undefined {
    const found = steps.find((step) => step.key === key);
    if (found || steps.length === 0) return found;
    const position = all.findIndex((step) => step.key === key);
    return steps.find((step) => all.indexOf(step) > position) ?? steps[steps.length - 1];
}

export function neighbor(steps: WizardStep[], key: string, direction: 1 | -1): WizardStep | undefined {
    const index = steps.findIndex((step) => step.key === key);
    return index < 0 ? undefined : steps[index + direction];
}

export function firstStepWithError(
    steps: WizardStep[],
    errors: Record<string, string | undefined>,
): WizardStep | undefined {
    return steps.find((step) => step.fieldNames.some((name) => fieldError(errors, name) !== undefined));
}

export function stepHasError(step: WizardStep, errors: Record<string, string | undefined>): boolean {
    return step.fieldNames.some((name) => fieldError(errors, name) !== undefined);
}

export function reachableSteps(steps: WizardStep[], passed: ReadonlySet<string>, skippable: boolean): Set<string> {
    if (skippable) return new Set(steps.map((step) => step.key));
    const reachable = new Set<string>();
    for (const step of steps) {
        reachable.add(step.key);
        if (!passed.has(step.key)) break;
    }
    return reachable;
}

export function stepsBefore(steps: WizardStep[], key: string | undefined): Set<string> {
    const index = steps.findIndex((step) => step.key === key);
    return new Set(index <= 0 ? [] : steps.slice(0, index).map((step) => step.key));
}

export interface WizardProgress {
    position: number;
    total: number;
    percent: number;
}

export function progress(steps: WizardStep[], key: string | undefined): WizardProgress {
    const index = Math.max(
        steps.findIndex((step) => step.key === key),
        0,
    );
    const total = steps.length;
    return {
        position: index + 1,
        total,
        percent: total <= 1 ? 100 : Math.round((index / (total - 1)) * 100),
    };
}

export function withStepQuery(search: string, param: string, key: string): string {
    const params = new URLSearchParams(search);
    params.set(param, key);
    const query = params.toString();
    return query === '' ? '' : `?${query}`;
}

export function requiredErrors(
    fields: Field[],
    names: string[],
    values: Record<string, unknown>,
): Record<string, string> {
    const errors: Record<string, string> = {};
    for (const field of fields) {
        if (!names.includes(field.name)) continue;
        const status = fieldStatus(field, values);
        if (!status.hidden && !status.disabled && status.required && isBlank(values[field.name])) {
            errors[field.name] = `The ${field.label.toLowerCase()} field is required.`;
        }
    }
    return errors;
}
