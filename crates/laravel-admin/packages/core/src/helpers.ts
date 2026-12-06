import type {
    AdminShared,
    BadgeColor,
    CursorPaginator,
    Field,
    FieldOption,
    NavigationGroup,
    NavigationItem,
    Paginator,
    PaginatorLink,
} from './types';

/** String form of a scalar value; empty for null, undefined and objects. */
export function scalarString(value: unknown): string {
    return typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean' ? String(value) : '';
}

export function fieldOptions(field: Field): FieldOption[] {
    const options = field.props.options;
    return Array.isArray(options) ? (options as FieldOption[]) : [];
}

/** Maps a raw `<select>` string back to the option's original value (string or number), or null. */
export function optionValue(field: Field, raw: string): string | number | null {
    return fieldOptions(field).find((option) => scalarString(option.value) === raw)?.value ?? null;
}

/** A field whose value is a list: multi-selects, checkbox lists, tags, and toggle buttons that allow several. */
export function isMultiple(field: Field): boolean {
    return field.type === 'multiselect' || field.props.multiple === true;
}

/** A field whose value is true or false. */
export function isBoolean(field: Field): boolean {
    return field.type === 'checkbox' || field.type === 'toggle';
}

/** A field that picks one of its options. */
export function isChoice(field: Field): boolean {
    return field.type === 'select' || field.type === 'radio' || (field.type === 'toggle-buttons' && !isMultiple(field));
}

/** A field that only shows something; it has no value to hold or send. */
export function isDisplay(field: Field): boolean {
    return field.type === 'placeholder';
}

/** A JSON column may arrive as text. */
function parsed(value: unknown): unknown {
    if (typeof value !== 'string') return value;
    try {
        return JSON.parse(value);
    } catch {
        return value;
    }
}

/** What a field holds before the user edits it: the record's value, else the field's default. */
export function initialValue(field: Field, given: unknown): unknown {
    const value = given === undefined ? field.default : given;
    const empty = value === null || value === undefined;
    if (isBoolean(field)) return value === true || value === 1 || value === '1' || value === 'true';
    if (field.type === 'key-value') {
        const map = parsed(value);
        return typeof map === 'object' && map !== null && !Array.isArray(map) ? map : {};
    }
    if (field.type === 'repeater') {
        const items = parsed(value);
        return Array.isArray(items)
            ? items.map((item) =>
                  typeof item === 'object' && item !== null
                      ? initialFormValues(field.schema?.fields ?? [], item as Record<string, unknown>)
                      : initialFormValues(field.schema?.fields ?? []),
              )
            : [];
    }
    if (isMultiple(field)) {
        const items = parsed(value);
        return Array.isArray(items) ? items : [];
    }
    if (isChoice(field)) return empty ? null : optionValue(field, scalarString(value));
    // A password never comes from the server, and a number input holds the text the user types.
    if (field.props.secret === true) return '';
    return empty ? '' : value;
}

export function initialFormValues(fields: Field[], values: Record<string, unknown> = {}): Record<string, unknown> {
    return Object.fromEntries(
        fields
            .filter((field) => !isDisplay(field))
            .map((field) => [field.name, initialValue(field, values[field.name])]),
    );
}

/** The values of the form that have a place in `fields`, such as an item of a repeater with a new field. */
export function blankItem(fields: Field[]): Record<string, unknown> {
    return initialFormValues(fields);
}

export function formatCell(value: unknown): string {
    if (value === null || value === undefined) return '';
    if (typeof value === 'string') return formatTimestamp(value) ?? value;
    if (typeof value === 'number' || typeof value === 'boolean' || typeof value === 'bigint') return String(value);
    return JSON.stringify(value);
}

/** Renders ISO timestamps as `YYYY-MM-DD HH:MM` in UTC so server and client output match. */
function formatTimestamp(value: string): string | null {
    return formatDate(value, 'datetime');
}

/** Formats an ISO timestamp in UTC as `YYYY-MM-DD` or `YYYY-MM-DD HH:MM`; null when it is not one. */
export function formatDate(value: unknown, format: 'date' | 'datetime' = 'datetime'): string | null {
    if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}T.*(?:Z|[+-]\d{2}:?\d{2})$/i.test(value)) return null;
    const time = Date.parse(value);
    if (Number.isNaN(time)) return null;
    const iso = new Date(time).toISOString();
    return format === 'date' ? iso.slice(0, 10) : `${iso.slice(0, 10)} ${iso.slice(11, 16)}`;
}

const badgeColors: BadgeColor[] = ['gray', 'green', 'yellow', 'red', 'blue'];

/** Badge color for a cell value from `props.colors`; unknown values fall back to gray. */
export function badgeColor(colors: unknown, value: unknown): BadgeColor {
    if (typeof colors !== 'object' || colors === null || value === null || value === undefined) return 'gray';
    const color = (colors as Record<string, unknown>)[scalarString(value)];
    return badgeColors.find((known) => known === color) ?? 'gray';
}

const entities: Record<string, string> = {
    '&laquo;': '«',
    '&raquo;': '»',
    '&amp;': '&',
    '&lt;': '<',
    '&gt;': '>',
    '&quot;': '"',
    '&#039;': "'",
    '&nbsp;': ' ',
};

export function decodeEntities(text: string): string {
    return text.replace(/&(?:[a-z]+|#\d+);/gi, (match) => entities[match.toLowerCase()] ?? match);
}

/** True for the rows of a table that uses cursor pagination: no totals, only Previous and Next. */
export function isCursorPaginator<T>(rows: Paginator<T> | CursorPaginator<T>): rows is CursorPaginator<T> {
    return 'mode' in rows && rows.mode === 'cursor';
}

/** Page-number links only, dropping the Previous/Next entries the server includes. */
export function pageLinks(links: PaginatorLink[]): PaginatorLink[] {
    return links.filter((link) => /^\d+$/.test(decodeEntities(link.label).trim()) || link.label === '...');
}

export function navigationGroups(navigation: AdminShared['navigation']): NavigationGroup[] {
    const grouped = navigation.every((entry) => 'items' in entry);
    return grouped ? (navigation as NavigationGroup[]) : [{ label: null, items: navigation as NavigationItem[] }];
}
