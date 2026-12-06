import { router, usePage } from '@inertiajs/react';
import type { TableChange, TableData, TableSelection, ViewState } from '@laravel-admin/core';
import {
    columnStorageKey,
    defaultHidden,
    emptySelection,
    isCursorPaginator,
    isSelected,
    pageSelection,
    parseHidden,
    savedViewUrl,
    selectAllMatching,
    selectedCount,
    shareAssistantSelection,
    t,
    tableIsFiltered,
    tableUrl,
    toggleHidden,
    togglePage,
    toggleRow,
    usableActions,
    visibleColumns,
} from '@laravel-admin/core';
import { Columns3Icon, GripVertical, Search, X } from 'lucide-react';
import { useEffect, useEffectEvent, useId, useMemo, useRef, useState, type ReactNode } from 'react';
import { toast } from 'sonner';
import ActionButton from '../actions/ActionButton';
import IconTooltip from '../ui/icon-tooltip';
import BulkActionBar from '../actions/BulkActionBar';
import RowActions from '../actions/RowActions';
import useActionRunner from '../actions/useActionRunner';
import Button, { ButtonLink } from '../Button';
import Pagination from './Pagination';
import SearchableFilter from './SearchableFilter';
import { TableContext } from './TableContext';
import DateRangeFilter from './DateRangeFilter';
import GroupByMenu from './GroupByMenu';
import QueryBuilderFilter from './QueryBuilderFilter';
import TableViews from './TableViews';
import TableRenderer from './TableRenderer';
import {
    DropdownMenu,
    DropdownMenuCheckboxItem,
    DropdownMenuContent,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '../ui/dropdown-menu';
import { Input } from '../ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../ui/select';

export interface DataTableProps {
    table: TableData;
    /** Label of the per-row link, shown only for rows that have a `url`. Defaults to "Edit". */
    rowLinkLabel?: string;
    /** Shown when there are no records at all. */
    empty?: ReactNode;
    /** Shown when the current search or filters match nothing. */
    emptyFiltered?: ReactNode;
    /**
     * The Inertia prop(s) that hold this table (`"table"`, `"relations"`, `"widgets"`). Searching, sorting,
     * filtering and paging then reload only those props instead of the whole page. Without it they reload everything.
     */
    only?: string | string[];
    /** The props to reload after an action ran, such as `['table', 'widgets']`. Defaults to `only`. */
    reloadAfterAction?: string | string[];
    highlight?: ReadonlySet<string>;
}

const SEARCH_DELAY = 300;

// Radix has no empty item value, so "no filter" needs a stand-in.
const ALL = '__all__';

/** Searchable, sortable, filterable, paginated table driven by server-provided `TableData`. Works on any Inertia page. */
export default function DataTable({
    table,
    rowLinkLabel,
    empty,
    emptyFiltered,
    only,
    reloadAfterAction = only,
    highlight,
}: DataTableProps) {
    const page = usePage();
    const searchId = useId();
    const [processing, setProcessing] = useState(false);
    const serverSearch = table.search ?? '';
    const [search, setSearch] = useState(serverSearch);
    const [seenServerSearch, setSeenServerSearch] = useState(serverSearch);
    const [sentSearch, setSentSearch] = useState(serverSearch);
    // The selection lives with the table, not the page of rows: it survives paging, sorting, searching and
    // filtering (our visits keep this component mounted) and goes away when the user leaves the page.
    const [selection, setSelection] = useState<TableSelection>(emptySelection);
    useEffect(() => {
        shareAssistantSelection([...selection.rows.keys()]);
        return () => shareAssistantSelection([]);
    }, [selection]);
    const toggleable = table.columns.filter((column) => column.toggleable === true);
    const storageKey = columnStorageKey(table);
    const [hidden, setHidden] = useState<string[]>(() => table.views?.hidden ?? defaultHidden(table.columns));
    // The user's choice is read after mounting, so server and browser render the same first markup.
    useEffect(() => {
        if (table.views?.hidden) return;
        try {
            const stored = parseHidden(window.localStorage.getItem(storageKey));
            if (stored) setHidden(stored);
        } catch {
            // Storage can be blocked; the defaults stay.
        }
    }, [storageKey]);
    function applyHidden(next: string[]) {
        setHidden(next);
        try {
            window.localStorage.setItem(storageKey, JSON.stringify(next));
        } catch {
            // The choice then lasts until the page is left.
        }
    }
    function toggleColumn(name: string) {
        applyHidden(toggleHidden(hidden, name));
    }
    const shownColumns = useMemo(() => visibleColumns(table.columns, hidden), [table.columns, hidden]);
    const context = useMemo(
        () => ({
            table,
            only: reloadAfterAction === undefined ? undefined : [reloadAfterAction].flat(),
        }),
        [table, reloadAfterAction],
    );
    const runner = useActionRunner(table, {
        only: reloadAfterAction === undefined ? undefined : [reloadAfterAction].flat(),
        onSuccess: ({ bulk, keys }) =>
            setSelection((current) => {
                if (bulk) return emptySelection;
                // A row action may have removed or changed the row; drop it from the selection.
                const rows = new Map(current.rows);
                for (const key of keys) rows.delete(key);
                return { ...current, rows };
            }),
    });

    // Pick up server-side changes (reset, back/forward) but never clobber text typed while a request was in flight.
    if (serverSearch !== seenServerSearch) {
        setSeenServerSearch(serverSearch);
        if (serverSearch.trim() !== sentSearch.trim()) {
            setSearch(serverSearch);
            setSentSearch(serverSearch);
        }
    }

    const issued = useRef<{ url: string; cancel: () => void } | null>(null);

    const visit = useEffectEvent((change: TableChange) => {
        const base = issued.current?.url ?? page.url;
        let location = new URL(base, 'http://localhost');
        const typed = search.trim();
        const typedTerm = new URLSearchParams(location.search).get(table.params.search) ?? '';
        if (change.search === undefined && !change.reset && typed !== typedTerm.trim()) {
            location = new URL(tableUrl(table, { search: typed }, location), 'http://localhost');
            setSentSearch(search);
        }
        const url = tableUrl(table, change, location);
        issued.current?.cancel();
        const entry: { url: string; cancel: () => void } = {
            url,
            cancel: () => {},
        };
        issued.current = entry;
        router.get(
            url,
            {},
            {
                only: only === undefined ? undefined : [only].flat(),
                preserveState: true,
                preserveScroll: true,
                replace: true,
                onCancelToken: (token) => {
                    entry.cancel = () => token.cancel();
                },
                onStart: () => setProcessing(true),
                onFinish: () => {
                    if (issued.current === entry) {
                        issued.current = null;
                        setProcessing(false);
                    }
                },
            },
        );
    });

    const open = useEffectEvent((url: string) => {
        issued.current?.cancel();
        const entry: { url: string; cancel: () => void } = {
            url,
            cancel: () => {},
        };
        issued.current = entry;
        router.get(
            url,
            {},
            {
                only: only === undefined ? undefined : [only].flat(),
                preserveState: true,
                preserveScroll: true,
                replace: true,
                onCancelToken: (token) => {
                    entry.cancel = () => token.cancel();
                },
                onStart: () => setProcessing(true),
                onFinish: () => {
                    if (issued.current === entry) {
                        issued.current = null;
                        setProcessing(false);
                    }
                },
            },
        );
    });

    function showSavedView(state: ViewState) {
        const hiddenByView = table.columns
            .filter((column) => state.hidden.includes(column.name))
            .map((column) => column.name);
        if (state.hidden.length > 0 || hidden.length > 0) applyHidden(hiddenByView);
        open(savedViewUrl(table, state, new URL(issued.current?.url ?? page.url, 'http://localhost')));
    }

    function reorderRows(keys: string[], done: (saved: boolean) => void) {
        if (table.reorder?.url == null) return;
        router.post(
            table.reorder.url,
            { keys },
            {
                only: reloadAfterAction === undefined ? undefined : [reloadAfterAction].flat(),
                preserveScroll: true,
                preserveState: true,
                onSuccess: () => done(true),
                onError: (errors) => {
                    done(false);
                    toast.error(Object.values(errors)[0] ?? t('table.reorder_failed'));
                },
            },
        );
    }

    useEffect(() => {
        if (search.trim() === serverSearch.trim() || search.trim() === sentSearch.trim()) return;
        const timer = window.setTimeout(() => {
            setSentSearch(search);
            visit({ search: search.trim() });
        }, SEARCH_DELAY);
        const stopWaiting = router.on('before', (event) => {
            if (event.detail.visit.url.pathname !== window.location.pathname) window.clearTimeout(timer);
        });
        return () => {
            window.clearTimeout(timer);
            stopWaiting();
        };
    }, [search, serverSearch, sentSearch]);

    const reset = () => {
        setSearch('');
        visit({ reset: true });
    };

    const filtered = tableIsFiltered(table);
    const rows = table.rows;
    const fallbackEmpty = filtered ? (
        <div className="flex flex-col items-center gap-3 px-6 py-14 text-center">
            <p className="font-medium">{t('table.no_results')}</p>
            <p className="max-w-sm text-sm text-muted-foreground">
                {table.views?.active ? t('table.empty_view') : t('table.empty_filtered')}
            </p>
            <Button variant="secondary" onClick={reset}>
                {t('table.clear_filters')}
            </Button>
        </div>
    ) : (
        <div className="flex flex-col items-center gap-2 px-6 py-14 text-center">
            <p className="font-medium">{t('table.empty_title')}</p>
            <p className="max-w-sm text-sm text-muted-foreground">{t('table.empty_text')}</p>
        </div>
    );

    const headerActions = usableActions(table, table.headerActions);
    const showToolbar =
        table.searchable ||
        table.filters.length > 0 ||
        headerActions.length > 0 ||
        toggleable.length > 0 ||
        (table.grouping?.options.length ?? 0) > 0 ||
        table.reorder?.url != null;
    const multiPage = isCursorPaginator(rows)
        ? rows.nextCursor !== null || rows.prevCursor !== null
        : rows.last_page > 1;
    const bulkActions = usableActions(table, table.bulkActions);
    const selectedRows = selectedCount(selection, table);
    const hasRowActions = table.actions.length > 0;

    return (
        <div className="flex flex-col gap-3" aria-busy={processing}>
            <TableViews
                table={table}
                hidden={hidden}
                only={only === undefined ? undefined : [only].flat()}
                onShowAll={() => {
                    setSearch('');
                    visit({ reset: true });
                }}
                onShowPreset={(slug) => visit({ view: slug })}
                onShowSaved={showSavedView}
            />
            {showToolbar && (
                <div className="flex flex-wrap items-center gap-2">
                    {table.searchable && (
                        <form
                            role="search"
                            onSubmit={(event) => {
                                event.preventDefault();
                                setSentSearch(search);
                                visit({ search: search.trim() });
                            }}
                            className="min-w-48 flex-1 sm:max-w-xs"
                        >
                            <label htmlFor={searchId} className="sr-only">
                                {t('common.search')}
                            </label>
                            <div className="relative">
                                <Search
                                    className="pointer-events-none absolute top-1/2 start-2.5 size-4 -translate-y-1/2 text-muted-foreground"
                                    aria-hidden
                                />
                                <Input
                                    id={searchId}
                                    type="search"
                                    value={search}
                                    onChange={(event) => setSearch(event.target.value)}
                                    placeholder={t('common.search_placeholder')}
                                    autoComplete="off"
                                    className="bg-card ps-8"
                                />
                            </div>
                        </form>
                    )}
                    {table.filters.map((filter) =>
                        filter.type === 'date_range' ? (
                            <DateRangeFilter
                                key={filter.name}
                                filter={filter}
                                onChange={(value) => visit({ filter: { name: filter.name, value } })}
                            />
                        ) : filter.type === 'query' ? (
                            <QueryBuilderFilter
                                key={filter.name}
                                filter={filter}
                                onChange={(value) => visit({ filter: { name: filter.name, value } })}
                            />
                        ) : filter.searchable ? (
                            <SearchableFilter
                                key={filter.name}
                                filter={filter}
                                onChange={(value) => visit({ filter: { name: filter.name, value } })}
                            />
                        ) : (
                            <Select
                                key={filter.name}
                                value={filter.value ?? ALL}
                                onValueChange={(value) =>
                                    visit({
                                        filter: {
                                            name: filter.name,
                                            value: value === ALL ? '' : value,
                                        },
                                    })
                                }
                            >
                                <SelectTrigger
                                    aria-label={filter.label}
                                    className={`bg-card ${filter.value === null ? 'text-muted-foreground' : 'border-foreground/30 font-medium'}`}
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent position="popper">
                                    <SelectItem value={ALL}>
                                        {t('table.all_of', { label: filter.label.toLowerCase() })}
                                    </SelectItem>
                                    {filter.options.map((option) => (
                                        <SelectItem key={String(option.value)} value={String(option.value)}>
                                            {option.label}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        ),
                    )}
                    {table.grouping && table.grouping.options.length > 0 && (
                        <GroupByMenu grouping={table.grouping} onChange={(group) => visit({ group })} />
                    )}
                    {filtered && (
                        <Button variant="ghost" onClick={reset} className="text-muted-foreground">
                            <X /> Clear
                        </Button>
                    )}
                    {(headerActions.length > 0 || toggleable.length > 0 || table.reorder?.url != null) && (
                        <div className="ms-auto flex flex-wrap items-center gap-2">
                            {table.reorder?.url != null && (
                                <IconTooltip label={table.reorder.enabled ? undefined : t('table.reorder')}>
                                    <Button
                                        variant="secondary"
                                        aria-pressed={table.reorder.enabled}
                                        aria-label={table.reorder.enabled ? undefined : t('table.reorder')}
                                        className={
                                            table.reorder.enabled
                                                ? 'border-foreground/30 bg-accent'
                                                : 'size-9 bg-card px-0'
                                        }
                                        onClick={() =>
                                            visit({
                                                sortBy: table.reorder?.enabled ? null : table.reorder?.column,
                                                ...(table.reorder?.enabled || !table.grouping?.active
                                                    ? {}
                                                    : { group: 'none' }),
                                            })
                                        }
                                    >
                                        <GripVertical aria-hidden />
                                        {table.reorder.enabled && t('table.done_reordering')}
                                    </Button>
                                </IconTooltip>
                            )}
                            {toggleable.length > 0 && (
                                <DropdownMenu>
                                    <IconTooltip label={t('table.columns')}>
                                        <DropdownMenuTrigger asChild>
                                            <Button
                                                variant="secondary"
                                                aria-label={t('table.columns')}
                                                className="size-9 bg-card px-0"
                                            >
                                                <Columns3Icon aria-hidden />
                                            </Button>
                                        </DropdownMenuTrigger>
                                    </IconTooltip>
                                    <DropdownMenuContent align="end" className="min-w-44">
                                        <DropdownMenuLabel>{t('table.show_columns')}</DropdownMenuLabel>
                                        <DropdownMenuSeparator />
                                        {toggleable.map((column) => (
                                            <DropdownMenuCheckboxItem
                                                key={column.name}
                                                checked={!hidden.includes(column.name)}
                                                onSelect={(event) => event.preventDefault()}
                                                onCheckedChange={() => toggleColumn(column.name)}
                                            >
                                                {column.label}
                                            </DropdownMenuCheckboxItem>
                                        ))}
                                    </DropdownMenuContent>
                                </DropdownMenu>
                            )}
                            {headerActions.map((action) =>
                                action.link && action.url ? (
                                    <ButtonLink key={action.name} href={action.url} variant="secondary">
                                        {action.label}
                                    </ButtonLink>
                                ) : (
                                    <ActionButton
                                        key={action.name}
                                        action={action}
                                        compact
                                        onRun={(opener) => runner.request(action, [], opener)}
                                        className={`h-9 border bg-card shadow-xs ${action.iconOnly ? 'w-9' : 'px-3'}`}
                                    />
                                ),
                            )}
                        </div>
                    )}
                </div>
            )}
            {selectedRows > 0 && bulkActions.length > 0 && (
                <BulkActionBar
                    table={table}
                    selection={selection}
                    rows={rows.data}
                    runner={runner}
                    onClear={() => setSelection(emptySelection)}
                    onSelectAllMatching={() => setSelection(selectAllMatching(table))}
                />
            )}
            <div className={processing ? 'opacity-60 transition-opacity' : 'transition-opacity'}>
                <TableContext value={context}>
                    <TableRenderer
                        columns={shownColumns}
                        rows={rows.data}
                        highlight={highlight}
                        sort={table.sort}
                        onSort={(column) => visit({ sort: column })}
                        rowLinkLabel={rowLinkLabel}
                        renderActions={
                            hasRowActions ? (row) => <RowActions table={table} row={row} runner={runner} /> : undefined
                        }
                        selection={
                            bulkActions.length > 0
                                ? {
                                      isSelected: (key) => isSelected(selection, table, key),
                                      state: pageSelection(selection, table, rows.data),
                                      onToggle: (row) => setSelection(toggleRow(selection, table, rows.data, row)),
                                      onTogglePage: () => setSelection(togglePage(selection, table, rows.data)),
                                  }
                                : undefined
                        }
                        grouping={
                            table.grouping?.active
                                ? {
                                      column: table.grouping.active,
                                      label: table.grouping.column,
                                      groups: table.grouping.groups,
                                  }
                                : undefined
                        }
                        summaries={
                            table.summaries
                                ? {
                                      page: table.summaries.page,
                                      total: table.summaries.total,
                                      showPage: multiPage,
                                      totalLabel: multiPage
                                          ? filtered
                                              ? t('table.all_matching_rows')
                                              : t('table.all_rows')
                                          : t('common.total'),
                                  }
                                : undefined
                        }
                        reorder={
                            table.reorder?.url != null
                                ? { enabled: table.reorder.enabled, onReorder: reorderRows }
                                : undefined
                        }
                        footer={<Pagination paginator={rows} only={only} />}
                        empty={filtered ? (emptyFiltered ?? fallbackEmpty) : (empty ?? fallbackEmpty)}
                    />
                </TableContext>
            </div>
            {runner.dialog}
        </div>
    );
}
