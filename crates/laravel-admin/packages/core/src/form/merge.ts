import { fieldOptions, isBoolean, scalarString } from '../helpers';
import { t } from '../i18n';
import type { Field } from '../types';

export interface FieldConflict {
    name: string;
    mine: unknown;
    theirs: unknown;
}

export interface FormMerge {
    values: Record<string, unknown>;
    updated: string[];
    conflicts: FieldConflict[];
}

function blank(value: unknown): boolean {
    return value === null || value === undefined || value === '';
}

function isScalar(value: unknown): boolean {
    return typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean';
}

export function sameValue(left: unknown, right: unknown): boolean {
    if (left === right) return true;
    if (blank(left) && blank(right)) return true;
    if (blank(left) || blank(right)) return false;
    if (typeof left !== 'object' || typeof right !== 'object') {
        return typeof left !== 'object' && typeof right !== 'object' && scalarString(left) === scalarString(right);
    }
    if (Array.isArray(left) || Array.isArray(right)) {
        if (!Array.isArray(left) || !Array.isArray(right) || left.length !== right.length) return false;
        if ([...left, ...right].every(isScalar)) {
            const sorted = (items: unknown[]) => items.map(scalarString).sort();
            const other = sorted(right);
            return sorted(left).every((item, index) => item === other[index]);
        }
        return left.every((item, index) => sameValue(item, right[index]));
    }
    const a = left as Record<string, unknown>;
    const b = right as Record<string, unknown>;
    const names = new Set([...Object.keys(a), ...Object.keys(b)]);
    for (const name of names) if (!sameValue(a[name], b[name])) return false;
    return true;
}

export function mergeFormValues(
    base: Record<string, unknown>,
    mine: Record<string, unknown>,
    theirs: Record<string, unknown>,
): FormMerge {
    const values = { ...mine };
    const updated: string[] = [];
    const conflicts: FieldConflict[] = [];
    for (const name of Object.keys(theirs)) {
        if (sameValue(theirs[name], base[name])) continue;
        if (sameValue(mine[name], theirs[name])) continue;
        if (sameValue(mine[name], base[name])) {
            values[name] = theirs[name];
            updated.push(name);
        } else {
            conflicts.push({ name, mine: mine[name], theirs: theirs[name] });
        }
    }
    return { values, updated, conflicts };
}

export function changedFields(base: Record<string, unknown>, current: Record<string, unknown>): string[] {
    return Object.keys(current).filter((name) => !sameValue(current[name], base[name]));
}

const MAX_TEXT = 160;

function clip(text: string): string {
    const collapsed = text.replace(/\s+/g, ' ').trim();
    return collapsed.length > MAX_TEXT ? `${collapsed.slice(0, MAX_TEXT - 1)}…` : collapsed;
}

function plain(html: string): string {
    return html.replace(/<[^>]*>/g, ' ');
}

export function fieldValueText(field: Field | undefined, value: unknown): string {
    if (blank(value) || (Array.isArray(value) && value.length === 0)) return t('common.empty', {}, '—');
    if (field && isBoolean(field)) return value === true ? t('common.yes') : t('common.no');
    if (typeof value === 'boolean') return value ? t('common.yes') : t('common.no');
    const options = field ? fieldOptions(field) : [];
    const label = (item: unknown) =>
        options.find((option) => scalarString(option.value) === scalarString(item))?.label ?? scalarString(item);
    if (Array.isArray(value)) {
        if (value.every((item) => typeof item !== 'object' || item === null)) return clip(value.map(label).join(', '));
        return t('merge.items', { count: value.length }, `${value.length}`);
    }
    if (typeof value === 'object') {
        const entries = Object.entries(value as Record<string, unknown>);
        return clip(entries.map(([name, item]) => `${name}: ${scalarString(item)}`).join(', '));
    }
    if (options.length > 0) return clip(label(value));
    const text = scalarString(value);
    return clip(field?.type === 'rich-editor' ? plain(text) : text);
}
