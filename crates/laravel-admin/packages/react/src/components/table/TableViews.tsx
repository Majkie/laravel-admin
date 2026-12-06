import { router } from '@inertiajs/react';
import type { SavedView, TableData, ViewState } from '@laravel-admin/core';
import { activeView, currentViewState, t } from '@laravel-admin/core';
import { BookmarkPlus, Ellipsis, Star } from 'lucide-react';
import { useId, useState } from 'react';
import { toast } from 'sonner';
import { cn } from '../../lib/utils';
import Button from '../Button';
import { Checkbox } from '../ui/checkbox';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '../ui/dropdown-menu';
import { Input } from '../ui/input';
import { Label } from '../ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '../ui/popover';

interface TableViewsProps {
    table: TableData;
    hidden: string[];
    only?: string[];
    onShowAll: () => void;
    onShowPreset: (slug: string) => void;
    onShowSaved: (state: ViewState) => void;
}

const tab =
    'relative -mb-px inline-flex h-9 items-center gap-1.5 border-b-2 border-transparent px-3 text-sm whitespace-nowrap text-muted-foreground transition-colors hover:text-foreground focus-visible:z-10 focus-visible:rounded-md focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none aria-[current=page]:border-foreground aria-[current=page]:font-medium aria-[current=page]:text-foreground';

/** Tabs above the table: every row, the developer's presets, and the user's saved views. */
export default function TableViews({ table, hidden, only, onShowAll, onShowPreset, onShowSaved }: TableViewsProps) {
    const views = table.views;
    if (!views) return null;
    const active = activeView(table, hidden);
    const endpoint = table.actionsUrl;
    const visit = { only, preserveScroll: true, preserveState: true } as const;

    function post(operation: string, data: Record<string, unknown>, done?: string) {
        if (endpoint === null) return;
        router.post(`${endpoint}/views:${operation}`, data as never, {
            ...visit,
            onSuccess: () => done && toast.success(done),
            onError: (errors) => toast.error(Object.values(errors)[0] ?? t('views.change_failed')),
        });
    }

    const showsSave = views.savable && endpoint !== null && active.kind !== 'saved';
    if (views.presets.length === 0 && views.saved.length === 0 && !showsSave) return null;

    return (
        <nav aria-label={t('views.nav')} className="-mb-1 flex items-end gap-1 border-b">
            <div className="flex min-w-0 flex-1 items-end gap-1 overflow-x-auto [scrollbar-width:none]">
                <button
                    type="button"
                    className={tab}
                    aria-current={active.kind === 'all' ? 'page' : undefined}
                    onClick={onShowAll}
                >
                    {t('views.all')}
                </button>
                {views.presets.map((preset) => (
                    <button
                        key={preset.slug}
                        type="button"
                        className={tab}
                        aria-current={active.kind === 'preset' && active.slug === preset.slug ? 'page' : undefined}
                        onClick={() => onShowPreset(preset.slug)}
                    >
                        {preset.label}
                    </button>
                ))}
                {views.saved.map((view) => (
                    <SavedTab
                        key={view.id}
                        view={view}
                        current={active.kind === 'saved' && active.id === view.id}
                        onOpen={() => onShowSaved(view.state)}
                        onDefault={() => post('default', { id: view.default ? null : view.id })}
                        onDelete={() => post('delete', { id: view.id }, t('views.deleted'))}
                    />
                ))}
            </div>
            {showsSave && <SaveView table={table} hidden={hidden} only={only} />}
        </nav>
    );
}

function SavedTab({
    view,
    current,
    onOpen,
    onDefault,
    onDelete,
}: {
    view: SavedView;
    current: boolean;
    onOpen: () => void;
    onDefault: () => void;
    onDelete: () => void;
}) {
    return (
        <div
            className={cn(
                'group/tab relative -mb-px inline-flex items-center border-b-2 border-transparent',
                current && 'border-foreground',
            )}
        >
            <button
                type="button"
                className={cn(tab, 'border-b-0 pe-1', current && 'font-medium text-foreground')}
                aria-current={current ? 'page' : undefined}
                onClick={onOpen}
            >
                {view.default && (
                    <Star className="size-3 fill-current text-amber-500" aria-label={t('views.default')} />
                )}
                {view.name}
            </button>
            <DropdownMenu>
                <DropdownMenuTrigger asChild>
                    <button
                        type="button"
                        aria-label={t('views.options', { name: view.name })}
                        className="me-1 inline-flex size-6 items-center justify-center rounded-md text-muted-foreground opacity-60 transition hover:bg-accent hover:text-foreground hover:opacity-100 focus-visible:opacity-100 focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-none data-[state=open]:opacity-100"
                    >
                        <Ellipsis className="size-4" aria-hidden />
                    </button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start">
                    <DropdownMenuItem onSelect={onDefault}>
                        {view.default ? t('views.remove_default') : t('views.open_default')}
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem variant="destructive" onSelect={onDelete}>
                        {t('views.delete')}
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
        </div>
    );
}

function SaveView({ table, hidden, only }: { table: TableData; hidden: string[]; only?: string[] }) {
    const id = useId();
    const [open, setOpen] = useState(false);
    const [name, setName] = useState('');
    const [asDefault, setAsDefault] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);

    function save(event: { preventDefault: () => void }) {
        event.preventDefault();
        if (table.actionsUrl === null || name.trim() === '') return;
        setSaving(true);
        router.post(
            `${table.actionsUrl}/views:save`,
            { name: name.trim(), default: asDefault, state: currentViewState(table, hidden) } as never,
            {
                only,
                preserveScroll: true,
                preserveState: true,
                onSuccess: () => {
                    setOpen(false);
                    setName('');
                    setAsDefault(false);
                    setError(null);
                    toast.success(t('views.saved'));
                },
                onError: (errors) => setError(errors.name ?? Object.values(errors)[0] ?? t('views.save_failed')),
                onFinish: () => setSaving(false),
            },
        );
    }

    return (
        <Popover
            open={open}
            onOpenChange={(next) => {
                setOpen(next);
                if (next) setError(null);
            }}
        >
            <PopoverTrigger asChild>
                <Button variant="ghost" size="sm" className="mb-1 ms-1 shrink-0 text-muted-foreground">
                    <BookmarkPlus aria-hidden /> {t('views.save')}
                </Button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-[min(20rem,calc(100vw-2rem))] p-3">
                <form onSubmit={save} className="flex flex-col gap-3">
                    <div className="flex flex-col gap-1">
                        <p className="font-medium">{t('views.save_title')}</p>
                        <p className="text-sm text-muted-foreground">{t('views.save_help')}</p>
                    </div>
                    <div className="flex flex-col gap-1.5">
                        <Label htmlFor={`${id}-name`}>{t('common.name')}</Label>
                        <Input
                            id={`${id}-name`}
                            value={name}
                            maxLength={60}
                            autoComplete="off"
                            placeholder={t('views.name_placeholder')}
                            aria-invalid={error !== null}
                            aria-describedby={error ? `${id}-error` : undefined}
                            onChange={(event) => setName(event.target.value)}
                        />
                        {error && (
                            <p id={`${id}-error`} role="alert" className="text-sm text-destructive">
                                {error}
                            </p>
                        )}
                    </div>
                    <Label htmlFor={`${id}-default`} className="font-normal">
                        <Checkbox
                            id={`${id}-default`}
                            checked={asDefault}
                            onCheckedChange={(checked) => setAsDefault(checked === true)}
                        />
                        {t('views.default_checkbox')}
                    </Label>
                    <Button type="submit" disabled={saving || name.trim() === ''}>
                        {t('views.save')}
                    </Button>
                </form>
            </PopoverContent>
        </Popover>
    );
}
