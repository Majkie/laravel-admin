import type { SearchGroup, SearchResponse } from '@laravel-admin/core';
import { SEARCH_DELAY, searchable, searchRequestUrl } from '@laravel-admin/core';
import { useEffect, useState } from 'react';

export type SearchStatus = 'idle' | 'loading' | 'ready' | 'error';

export interface GlobalSearch {
    status: SearchStatus;
    groups: SearchGroup[];
}

export function useGlobalSearch(url: string | undefined, term: string, enabled: boolean): GlobalSearch {
    const [state, setState] = useState<GlobalSearch>({ status: 'idle', groups: [] });
    const active = enabled && url !== undefined && searchable(term);

    useEffect(() => {
        if (!active || url === undefined) {
            setState({ status: 'idle', groups: [] });
            return;
        }
        setState((current) => ({ status: 'loading', groups: current.groups }));
        const controller = new AbortController();
        const timer = window.setTimeout(() => {
            fetch(searchRequestUrl(url, term), {
                signal: controller.signal,
                credentials: 'same-origin',
                headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest' },
            })
                .then((response) => {
                    if (!response.ok) throw new Error(String(response.status));
                    return response.json() as Promise<SearchResponse>;
                })
                .then((body) => setState({ status: 'ready', groups: body.groups }))
                .catch((error: unknown) => {
                    if (error instanceof DOMException && error.name === 'AbortError') return;
                    setState({ status: 'error', groups: [] });
                });
        }, SEARCH_DELAY);
        return () => {
            window.clearTimeout(timer);
            controller.abort();
        };
    }, [active, url, term]);

    return active ? state : { status: 'idle', groups: [] };
}
