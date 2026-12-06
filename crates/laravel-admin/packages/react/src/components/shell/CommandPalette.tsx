import { router } from '@inertiajs/react';
import type { AdminShared, NavigationItem, RecentItem } from '@laravel-admin/core';
import {
    detailLine,
    matchesQuery,
    navigationGroups,
    parseRecent,
    pushRecent,
    searchable,
    t,
} from '@laravel-admin/core';
import { Clock, Loader2, Monitor, Moon, Search, Sun } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useGlobalSearch } from '../../hooks/useGlobalSearch';
import { Icon } from '../../icons';
import { canSwitchTheme, setTheme } from '../../theme';
import { Button } from '../ui/button';
import { CommandDialog, CommandGroup, CommandInput, CommandItem, CommandList, CommandSeparator } from '../ui/command';

interface Page {
    label: string;
    url: string;
    icon?: string | null;
}

interface Theme {
    label: string;
    value: 'light' | 'dark' | 'system';
    Mark: typeof Sun;
}

const themes: Theme[] = [
    { label: 'palette.light', value: 'light', Mark: Sun },
    { label: 'palette.dark', value: 'dark', Mark: Moon },
    { label: 'palette.system', value: 'system', Mark: Monitor },
];

function flatten(items: NavigationItem[], prefix = ''): Page[] {
    return items.flatMap((item) => {
        const label = prefix ? `${prefix} › ${item.label}` : item.label;
        const children = item.children ?? [];
        return children.length > 0 ? flatten(children, label) : [{ label, url: item.url, icon: item.icon }];
    });
}

function recentKey(admin: AdminShared): string {
    return `laravel-admin:recent:${admin.path}`;
}

function loadRecent(admin: AdminShared): RecentItem[] {
    try {
        return parseRecent(window.localStorage.getItem(recentKey(admin)));
    } catch {
        return [];
    }
}

function storeRecent(admin: AdminShared, recent: RecentItem[]) {
    try {
        window.localStorage.setItem(recentKey(admin), JSON.stringify(recent));
    } catch {
        return;
    }
}

/** Search every resource and jump to any page of the panel from the keyboard: ⌘K or Ctrl+K. */
export default function CommandPalette({ admin }: { admin: AdminShared }) {
    const [open, setOpen] = useState(false);
    const [term, setTerm] = useState('');
    const [recent, setRecent] = useState<RecentItem[]>([]);
    const search = useGlobalSearch(admin.searchUrl, term, open);

    useEffect(() => {
        function onKeyDown(event: KeyboardEvent) {
            if (event.key.toLowerCase() === 'k' && (event.metaKey || event.ctrlKey)) {
                event.preventDefault();
                setOpen((current) => !current);
            }
        }
        document.addEventListener('keydown', onKeyDown);
        return () => document.removeEventListener('keydown', onKeyDown);
    }, []);

    useEffect(() => {
        if (open) setRecent(loadRecent(admin));
        else setTerm('');
    }, [open, admin]);

    const groups = useMemo(
        () =>
            navigationGroups(admin.navigation).map((group) => ({
                label: group.label ?? t('palette.pages'),
                pages: flatten(group.items),
            })),
        [admin.navigation],
    );

    function visit(item: RecentItem) {
        const next = pushRecent(loadRecent(admin), item);
        storeRecent(admin, next);
        setOpen(false);
        router.visit(item.url);
    }

    const filtering = term.trim() !== '';
    const visiblePages = groups
        .map((group) => ({ ...group, pages: group.pages.filter((page) => matchesQuery(page.label, term)) }))
        .filter((group) => group.pages.length > 0);
    const visibleThemes = canSwitchTheme()
        ? themes.filter((theme) => matchesQuery(t('palette.theme_search', { label: t(theme.label) }), term))
        : [];
    const waiting = searchable(term) && (search.status === 'loading' || search.status === 'idle');
    const found = search.groups.reduce((total, group) => total + group.results.length, 0);
    const empty = filtering && !waiting && found === 0 && visiblePages.length === 0 && visibleThemes.length === 0;
    const status = waiting
        ? t('palette.searching')
        : search.status === 'error'
          ? t('palette.failed')
          : filtering
            ? t('palette.results', { count: found })
            : '';

    return (
        <>
            <Button
                variant="outline"
                size="sm"
                onClick={() => setOpen(true)}
                className="h-8 justify-start gap-2 px-2.5 font-normal text-muted-foreground sm:w-56"
            >
                <Search />
                <span className="hidden sm:inline">{t('common.search_placeholder')}</span>
                <span className="sr-only sm:hidden">{t('palette.search_goto')}</span>
                <kbd
                    dir="ltr"
                    className="ms-auto hidden rounded border bg-muted px-1.5 font-sans text-[0.6875rem] font-medium sm:inline"
                >
                    ⌘K
                </kbd>
            </Button>
            <CommandDialog
                open={open}
                onOpenChange={setOpen}
                shouldFilter={false}
                title={t('palette.title')}
                description={t('palette.description')}
            >
                <CommandInput value={term} onValueChange={setTerm} placeholder={t('palette.placeholder')} />
                <p role="status" className="sr-only">
                    {status}
                </p>
                <CommandList>
                    {!filtering && recent.length > 0 && (
                        <>
                            <CommandGroup heading={t('palette.recent')}>
                                {recent.map((item) => (
                                    <CommandItem
                                        key={item.url}
                                        value={`recent ${item.url}`}
                                        onSelect={() => visit(item)}
                                    >
                                        <Clock aria-hidden />
                                        <span className="truncate">{item.title}</span>
                                        {item.group && (
                                            <span className="ms-auto shrink-0 text-xs text-muted-foreground">
                                                {item.group}
                                            </span>
                                        )}
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                            <CommandSeparator aria-hidden />
                        </>
                    )}
                    {search.groups.map((group) => (
                        <CommandGroup key={group.resource} heading={group.label}>
                            {group.results.map((result) => (
                                <CommandItem
                                    key={result.url}
                                    value={`result ${result.url}`}
                                    onSelect={() => visit({ title: result.title, url: result.url, group: group.label })}
                                >
                                    <Icon name={group.icon} />
                                    <span className="flex min-w-0 flex-col">
                                        <span className="truncate">{result.title}</span>
                                        {result.details.length > 0 && (
                                            <span className="truncate text-xs text-muted-foreground">
                                                {detailLine(result.details)}
                                            </span>
                                        )}
                                    </span>
                                </CommandItem>
                            ))}
                        </CommandGroup>
                    ))}
                    {waiting && (
                        <div aria-hidden className="flex items-center gap-2 px-4 py-3 text-sm text-muted-foreground">
                            <Loader2 className="size-4 animate-spin motion-reduce:animate-none" />{' '}
                            {t('palette.searching')}
                        </div>
                    )}
                    {search.status === 'error' && (
                        <p className="px-4 py-3 text-sm text-destructive">{t('palette.failed')}</p>
                    )}
                    {visiblePages.map((group, index) => (
                        <CommandGroup key={group.label} heading={group.label}>
                            {group.pages.map((page) => (
                                <CommandItem
                                    key={page.url}
                                    value={`page ${page.url} ${index}`}
                                    onSelect={() =>
                                        visit({ title: page.label, url: page.url, group: t('palette.page') })
                                    }
                                >
                                    <Icon name={page.icon} />
                                    {page.label}
                                </CommandItem>
                            ))}
                        </CommandGroup>
                    ))}
                    {visibleThemes.length > 0 && (
                        <>
                            <CommandSeparator aria-hidden />
                            <CommandGroup heading={t('palette.appearance')}>
                                {visibleThemes.map(({ label, value, Mark }) => (
                                    <CommandItem
                                        key={value}
                                        value={`theme ${value}`}
                                        onSelect={() => {
                                            setOpen(false);
                                            setTheme(value);
                                        }}
                                    >
                                        <Mark /> {t(label)}
                                    </CommandItem>
                                ))}
                            </CommandGroup>
                        </>
                    )}
                    {empty && (
                        <p className="px-4 py-8 text-center text-sm text-muted-foreground">
                            {t('palette.nothing', { term: term.trim() })}
                        </p>
                    )}
                </CommandList>
            </CommandDialog>
        </>
    );
}
