import { Link } from '@inertiajs/react';
import { assistantCellText, assistantRecordsUrl, nextAssistantSort, t } from '@laravel-admin/core';
import type { AssistantRecords as Records, AssistantRecordsQuery, AssistantRecordsView } from '@laravel-admin/core';
import { ArrowDown, ArrowUp, ArrowUpRight, ChevronLeft, ChevronRight, ChevronsUpDown, Search, X } from 'lucide-react';
import { memo, useEffect, useRef, useState } from 'react';
import { cn } from '../../lib/utils';
import { Button } from '../ui/button';
import { Skeleton } from '../ui/skeleton';

const MAX_COLUMNS = 4;
const SEARCH_DELAY = 300;

function SortMark({ direction }: { direction: 'asc' | 'desc' | null }) {
    const Mark = direction === 'asc' ? ArrowUp : direction === 'desc' ? ArrowDown : ChevronsUpDown;
    return <Mark aria-hidden className={cn('size-3 shrink-0', direction === null && 'opacity-40')} />;
}

function AssistantRecords({ view }: { view: AssistantRecordsView }) {
    const [query, setQuery] = useState<AssistantRecordsQuery>({});
    const [records, setRecords] = useState<Records | null>(null);
    const [failed, setFailed] = useState(false);
    const [loading, setLoading] = useState(true);
    const [searching, setSearching] = useState(false);
    const [term, setTerm] = useState<string | null>(null);
    const field = useRef<HTMLInputElement>(null);
    const url = assistantRecordsUrl(view.url, query);

    useEffect(() => {
        const controller = new AbortController();
        setLoading(true);
        setFailed(false);
        fetch(url, {
            credentials: 'same-origin',
            signal: controller.signal,
            headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest' },
        })
            .then((response) => {
                if (!response.ok) throw new Error(String(response.status));
                return response.json() as Promise<Records>;
            })
            .then((body) => {
                setRecords(body);
                setLoading(false);
            })
            .catch((error: unknown) => {
                if (error instanceof DOMException && error.name === 'AbortError') return;
                setFailed(true);
                setLoading(false);
            });
        return () => controller.abort();
    }, [url]);

    useEffect(() => {
        if (term === null) return;
        const timer = window.setTimeout(
            () => setQuery(({ page: _page, cursor: _cursor, ...current }) => ({ ...current, search: term })),
            SEARCH_DELAY,
        );
        return () => window.clearTimeout(timer);
    }, [term]);

    useEffect(() => {
        if (searching) field.current?.focus();
    }, [searching]);

    if (failed) {
        return (
            <p className="rounded-lg border bg-background px-3 py-2 text-xs text-muted-foreground">
                {t('ai.records_failed')}
            </p>
        );
    }

    if (records === null) {
        return (
            <div
                className="flex flex-col gap-2 rounded-lg border bg-background p-3"
                role="status"
                aria-label={t('common.loading')}
            >
                <Skeleton className="h-4 w-32" />
                <Skeleton className="h-4 w-full" />
                <Skeleton className="h-4 w-full" />
                <Skeleton className="h-4 w-2/3" />
            </div>
        );
    }

    const columns = records.columns.slice(0, MAX_COLUMNS);
    const { pagination } = records;
    const sort = records.sort ?? null;
    const filters = records.filters ?? [];
    const turn = (page: Pick<AssistantRecordsQuery, 'page' | 'cursor'>) =>
        setQuery(({ page: _page, cursor: _cursor, ...current }) => ({ ...current, ...page }));
    const previous =
        pagination.mode === 'cursor'
            ? pagination.previousCursor
                ? { cursor: pagination.previousCursor }
                : null
            : (pagination.page ?? 1) > 1
              ? { page: (pagination.page ?? 1) - 1 }
              : null;
    const next =
        pagination.mode === 'cursor'
            ? pagination.nextCursor
                ? { cursor: pagination.nextCursor }
                : null
            : pagination.hasMore
              ? { page: (pagination.page ?? 1) + 1 }
              : null;
    const total = pagination.total ?? null;
    const searchOpen = searching || Boolean(records.search);

    function closeSearch() {
        setSearching(false);
        setTerm('');
    }

    return (
        <section
            className="overflow-hidden rounded-lg border bg-background"
            aria-label={view.title ?? records.title}
            aria-busy={loading}
        >
            <header className="flex items-center gap-1 border-b py-1.5 ps-3 pe-1.5">
                <h3 className="min-w-0 flex-1 truncate text-xs font-medium">{view.title ?? records.title}</h3>
                {total !== null && (
                    <span className="shrink-0 pe-1 text-xs text-muted-foreground tabular-nums">
                        {t('ai.records_total', { count: total })}
                    </span>
                )}
                {records.searchable && (
                    <Button
                        variant="ghost"
                        size="icon-xs"
                        aria-label={t('ai.records_search')}
                        aria-expanded={searchOpen}
                        title={t('ai.records_search')}
                        className={cn(searchOpen && 'bg-accent text-accent-foreground')}
                        onClick={() => (searchOpen ? closeSearch() : setSearching(true))}
                    >
                        <Search aria-hidden />
                    </Button>
                )}
                {records.indexUrl && (
                    <Button variant="ghost" size="icon-xs" asChild>
                        <Link href={records.indexUrl} aria-label={t('ai.records_open')} title={t('ai.records_open')}>
                            <ArrowUpRight aria-hidden className="rtl:-scale-x-100" />
                        </Link>
                    </Button>
                )}
            </header>
            {searchOpen && (
                <div className="flex items-center gap-2 border-b px-3 py-1.5">
                    <Search aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
                    <input
                        ref={field}
                        type="search"
                        value={term ?? records.search ?? ''}
                        onChange={(event) => setTerm(event.target.value)}
                        onKeyDown={(event) => {
                            if (event.key !== 'Escape') return;
                            event.preventDefault();
                            event.stopPropagation();
                            closeSearch();
                        }}
                        aria-label={t('ai.records_search')}
                        placeholder={t('common.search_placeholder')}
                        className="min-w-0 flex-1 bg-transparent text-base outline-none placeholder:text-muted-foreground md:text-xs [&::-webkit-search-cancel-button]:appearance-none"
                    />
                </div>
            )}
            {filters.length > 0 && (
                <ul className="flex flex-wrap gap-1 border-b px-3 py-1.5">
                    {filters.map((filter) => (
                        <li
                            key={filter.name}
                            className="flex max-w-full items-center gap-1 rounded-md bg-secondary py-0.5 ps-1.5 pe-0.5 text-[0.6875rem] text-secondary-foreground"
                        >
                            <span className="truncate">
                                <span className="text-muted-foreground">{filter.label}:</span> {filter.display}
                            </span>
                            <button
                                type="button"
                                aria-label={t('ai.records_filter_remove', { label: filter.label })}
                                onClick={() =>
                                    setQuery(({ page: _page, cursor: _cursor, ...current }) => ({
                                        ...current,
                                        dropped: [...(current.dropped ?? []), filter.name],
                                    }))
                                }
                                className="flex size-4 shrink-0 items-center justify-center rounded-sm text-muted-foreground outline-none hover:bg-background hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/60"
                            >
                                <X aria-hidden className="size-3" />
                            </button>
                        </li>
                    ))}
                </ul>
            )}
            {records.rows.length === 0 ? (
                <p className="px-3 py-4 text-center text-xs text-muted-foreground">{t('ai.records_empty')}</p>
            ) : (
                <div className={cn('overflow-x-auto transition-opacity', loading && 'opacity-60')}>
                    <table className="w-full text-xs">
                        <thead>
                            <tr className="text-muted-foreground">
                                {columns.map((column) => {
                                    const direction = sort?.column === column.name ? sort.direction : null;
                                    return (
                                        <th
                                            key={column.name}
                                            scope="col"
                                            aria-sort={
                                                direction === null
                                                    ? undefined
                                                    : direction === 'asc'
                                                      ? 'ascending'
                                                      : 'descending'
                                            }
                                            className="px-3 py-1.5 text-start font-medium whitespace-nowrap"
                                        >
                                            {column.sortable ? (
                                                <button
                                                    type="button"
                                                    title={t('ai.records_sort', { column: column.label })}
                                                    onClick={() =>
                                                        setQuery(({ page: _page, cursor: _cursor, ...current }) => ({
                                                            ...current,
                                                            sort: nextAssistantSort(sort, column.name),
                                                        }))
                                                    }
                                                    className={cn(
                                                        '-mx-1 flex items-center gap-1 rounded-sm px-1 outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/60',
                                                        direction !== null && 'text-foreground',
                                                    )}
                                                >
                                                    {column.label}
                                                    <SortMark direction={direction} />
                                                </button>
                                            ) : (
                                                column.label
                                            )}
                                        </th>
                                    );
                                })}
                            </tr>
                        </thead>
                        <tbody>
                            {records.rows.map((row) => (
                                <tr key={row.key} className="border-t hover:bg-accent/50">
                                    {columns.map((column, index) => {
                                        const value = assistantCellText(row.values[column.name]);
                                        return (
                                            <td
                                                key={column.name}
                                                className="max-w-44 truncate px-3 py-1.5"
                                                title={value}
                                            >
                                                {index === 0 && row.url ? (
                                                    <Link
                                                        href={row.url}
                                                        className="font-medium underline-offset-2 hover:underline"
                                                    >
                                                        {value}
                                                    </Link>
                                                ) : (
                                                    value
                                                )}
                                            </td>
                                        );
                                    })}
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            )}
            {(previous !== null || next !== null) && (
                <footer className="flex items-center justify-end gap-1 border-t px-2 py-1">
                    {pagination.mode === 'offset' && pagination.lastPage ? (
                        <span className="me-auto ps-1 text-xs text-muted-foreground tabular-nums">
                            {t('ai.records_page', { page: pagination.page ?? 1, pages: pagination.lastPage })}
                        </span>
                    ) : null}
                    <Button
                        variant="ghost"
                        size="icon-xs"
                        disabled={previous === null || loading}
                        aria-label={t('ai.records_previous')}
                        onClick={() => previous && turn(previous)}
                    >
                        <ChevronLeft aria-hidden className="rtl:-scale-x-100" />
                    </Button>
                    <Button
                        variant="ghost"
                        size="icon-xs"
                        disabled={next === null || loading}
                        aria-label={t('ai.records_next')}
                        onClick={() => next && turn(next)}
                    >
                        <ChevronRight aria-hidden className="rtl:-scale-x-100" />
                    </Button>
                </footer>
            )}
        </section>
    );
}

export default memo(AssistantRecords);
