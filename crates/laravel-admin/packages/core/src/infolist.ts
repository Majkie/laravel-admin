import { formatValue, truncateText } from './table/columns';
import { isBlank } from './form/condition';
import { formatCell, formatDate, scalarString } from './helpers';
import type {
    AdminShared,
    FieldOption,
    FormAction,
    FormSchema,
    PageChrome,
    RecordMeta,
    RelationData,
    ResourceMeta,
    RowAction,
    TableAction,
    TrashedState,
} from './types';

/** The read-only page of a record: an infolist of entries, the record's own actions, and its relation tables. */
export interface ViewProps extends PageChrome {
    admin: AdminShared;
    title: string;
    resource: ResourceMeta;
    record: RecordMeta;
    infolist: FormSchema;
    values: Record<string, unknown>;
    recordActions: RecordActionsData;
    relations: RelationData[];
    /** Null when the user may not edit this record. */
    editUrl: string | null;
    /** Null when the user may not delete this record. */
    deleteUrl: string | null;
    trashed?: TrashedState | null;
}

export interface RecordActionsData {
    actionsUrl: string | null;
    actions: TableAction[];
    row: { key: string; actions: RowAction[] };
}

export function valueAt(source: unknown, path: string): unknown {
    let current: unknown = source;
    for (const segment of path.split('.')) {
        if (current === null || typeof current !== 'object') return null;
        current = (current as Record<string, unknown>)[segment];
    }
    return current ?? null;
}

export function entryOptions(props: Record<string, unknown>): FieldOption[] {
    return Array.isArray(props.options) ? (props.options as FieldOption[]) : [];
}

export function entryLabel(props: Record<string, unknown>, value: unknown): string {
    const raw = scalarString(value);
    return entryOptions(props).find((option) => scalarString(option.value) === raw)?.label ?? raw;
}

export function entryItems(props: Record<string, unknown>, value: unknown): unknown[] {
    if (Array.isArray(value)) return value.flatMap((item) => (Array.isArray(item) ? item : [item]));
    return isBlank(value) ? [] : [value];
}

export function entryText(props: Record<string, unknown>, value: unknown): string {
    if (isBlank(value)) return '';
    const format = props.format;
    let text: string;
    if (format === 'date' || format === 'datetime') {
        text = formatDate(value, format) ?? formatCell(value);
    } else if (entryOptions(props).length > 0) {
        text = entryLabel(props, value);
    } else {
        text = formatValue(props, value) ?? (typeof value === 'object' ? JSON.stringify(value) : formatCell(value));
    }
    const limit = typeof props.limit === 'number' ? props.limit : null;
    text = truncateText(text, limit).text;
    const prefix = typeof props.prefix === 'string' ? props.prefix : '';
    const suffix = typeof props.suffix === 'string' ? props.suffix : '';
    return `${prefix}${text}${suffix}`;
}

export function entryUrl(props: Record<string, unknown>, value: unknown): string | null {
    if (typeof props.url === 'string') return props.url;
    if (props.url !== true) return null;
    const text = scalarString(value);
    return /^(https?:\/\/|mailto:|tel:|\/)/i.test(text) ? text : null;
}

export interface FormPageProps extends PageChrome {
    admin: AdminShared;
    title: string;
    description: string | null;
    form: FormSchema;
    values: Record<string, unknown>;
    action: FormAction;
    submitLabel: string;
    canSave: boolean;
    headerActions: RecordActionsData;
}
