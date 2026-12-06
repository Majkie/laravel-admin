export interface SearchDetail {
    label: string;
    value: string;
}

export interface SearchResult {
    key: string;
    title: string;
    details: SearchDetail[];
    url: string;
}

export interface SearchGroup {
    resource: string;
    label: string;
    icon: string | null;
    results: SearchResult[];
}

export interface SearchResponse {
    query: string;
    groups: SearchGroup[];
}

export interface RecentItem {
    title: string;
    url: string;
    group?: string;
}

export const MIN_SEARCH_LENGTH = 2;
export const SEARCH_DELAY = 250;
export const RECENT_LIMIT = 6;

export function searchable(term: string): boolean {
    return term.trim().length >= MIN_SEARCH_LENGTH;
}

export function searchRequestUrl(base: string, term: string): string {
    return `${base}?q=${encodeURIComponent(term.trim())}`;
}

export function detailLine(details: SearchDetail[]): string {
    return details.map((detail) => `${detail.label}: ${detail.value}`).join(' · ');
}

export function matchesQuery(label: string, term: string): boolean {
    const needle = term.trim().toLowerCase();
    return needle === '' || label.toLowerCase().includes(needle);
}

export function pushRecent(recent: RecentItem[], item: RecentItem, limit = RECENT_LIMIT): RecentItem[] {
    return [item, ...recent.filter((entry) => entry.url !== item.url)].slice(0, limit);
}

export function parseRecent(raw: string | null): RecentItem[] {
    if (raw === null) return [];
    try {
        const parsed: unknown = JSON.parse(raw);
        if (!Array.isArray(parsed)) return [];
        return parsed.filter(
            (entry): entry is RecentItem =>
                typeof entry === 'object' &&
                entry !== null &&
                typeof (entry as RecentItem).title === 'string' &&
                typeof (entry as RecentItem).url === 'string',
        );
    } catch {
        return [];
    }
}

export function flattenResults(groups: SearchGroup[]): SearchResult[] {
    return groups.flatMap((group) => group.results);
}
