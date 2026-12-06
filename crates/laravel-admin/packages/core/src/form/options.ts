import type { FieldOption } from '../types';

/** A page of options from an options endpoint: `{ options, hasMore }`. */
export interface OptionsPage {
    options: FieldOption[];
    /** True when more rows match than the page holds. */
    hasMore: boolean;
}

/** The options endpoint's URL for a search term, keeping any query string the URL already has. */
export function optionsSearchUrl(url: string, search: string, state?: Record<string, unknown> | null): string {
    const [path, query = ''] = url.split('?', 2);
    const params = new URLSearchParams(query);
    if (search.trim() === '') params.delete('search');
    else params.set('search', search.trim());
    // The form values a dependent select's scope reads, such as the chosen country.
    if (state) params.set('state', JSON.stringify(state));
    const text = params.toString();
    return text === '' ? path : `${path}?${text}`;
}

/** The options endpoint's URL for the rows with these keys. */
export function optionsIdsUrl(url: string, ids: (string | number)[]): string {
    const [path, query = ''] = url.split('?', 2);
    const params = new URLSearchParams(query);
    params.delete('search');
    params.delete('state');
    params.delete('ids');
    for (const id of ids) params.append('ids', String(id));
    return `${path}?${params.toString()}`;
}

async function getOptions(url: string, signal?: AbortSignal): Promise<OptionsPage> {
    const response = await fetch(url, {
        headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest' },
        credentials: 'same-origin',
        signal,
    });
    if (!response.ok) throw new Error(`Could not load options (${response.status}).`);
    const page = (await response.json()) as Partial<OptionsPage>;
    return { options: Array.isArray(page.options) ? page.options : [], hasMore: page.hasMore === true };
}

/**
 * Fetches one page of options for `search`. Pass a signal to abort the request when the search changes,
 * and `state` (the values a dependent select's scope reads) for a select that depends on other fields.
 */
export function fetchOptions(
    url: string,
    search: string,
    signal?: AbortSignal,
    state?: Record<string, unknown> | null,
): Promise<OptionsPage> {
    return getOptions(optionsSearchUrl(url, search, state), signal);
}

/** Fetches the options with these keys, with one request: the labels of values a control was given. */
export async function fetchOptionsByIds(
    url: string,
    ids: (string | number)[],
    signal?: AbortSignal,
): Promise<FieldOption[]> {
    if (ids.length === 0) return [];
    return (await getOptions(optionsIdsUrl(url, ids), signal)).options;
}

/** Options whose label contains `search`, ignoring case; every option for a blank search. */
export function filterOptions(options: FieldOption[], search: string): FieldOption[] {
    const needle = search.trim().toLowerCase();
    return needle === '' ? options : options.filter((option) => option.label.toLowerCase().includes(needle));
}
