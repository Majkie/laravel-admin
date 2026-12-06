import { fieldValueText, t } from '@laravel-admin/core';
import type { Field, FieldConflict } from '@laravel-admin/core';
import { Sparkles, TriangleAlert, Undo2 } from 'lucide-react';
import { createContext, useContext, type FocusEvent, type ReactNode } from 'react';
import { cn } from '../../lib/utils';
import { FieldEditors, presenceStyle, usePresence } from '../live/presence';
import { Button } from '../ui/button';

export interface FieldMarks {
    updated: ReadonlySet<string>;
    suggested: ReadonlySet<string>;
    conflicts: Record<string, FieldConflict>;
    resolve: (names: readonly string[], side: 'mine' | 'theirs') => void;
    revert: (names: readonly string[]) => void;
}

export const FieldMarksContext = createContext<FieldMarks | null>(null);
const NestedContext = createContext(false);

function Conflict({ field, conflict, marks }: { field: Field; conflict: FieldConflict; marks: FieldMarks }) {
    return (
        <div
            role="group"
            aria-label={t('merge.conflict_named', { field: field.label })}
            className="mt-2 flex flex-col gap-2 rounded-md border border-notice/35 bg-notice-soft p-3 text-sm motion-safe:animate-in motion-safe:fade-in motion-safe:slide-in-from-top-1"
        >
            <div className="flex items-start gap-2">
                <TriangleAlert aria-hidden className="mt-0.5 size-4 shrink-0 text-notice" />
                <div className="min-w-0">
                    <p className="font-medium">{t('merge.conflict_title')}</p>
                    <p className="mt-0.5 break-words text-muted-foreground">
                        {t('merge.their_value')}{' '}
                        <span className="font-medium text-foreground">{fieldValueText(field, conflict.theirs)}</span>
                    </p>
                </div>
            </div>
            <div className="flex flex-wrap gap-2 ps-6">
                <Button type="button" size="sm" variant="outline" onClick={() => marks.resolve([field.name], 'theirs')}>
                    {t('merge.use_theirs')}
                </Button>
                <Button type="button" size="sm" variant="ghost" onClick={() => marks.resolve([field.name], 'mine')}>
                    {t('merge.keep_mine')}
                </Button>
            </div>
        </div>
    );
}

export function FieldFrame({ field, children }: { field: Field; children: ReactNode }) {
    const marks = useContext(FieldMarksContext);
    const nested = useContext(NestedContext);
    const presence = usePresence();
    if (marks === null || nested) return children;

    const name = field.name;
    const editors = presence.editing[name] ?? [];
    const conflict = marks.conflicts[name];
    const suggested = marks.suggested.has(name);
    const updated = marks.updated.has(name);
    const tagged = editors.length > 0 || suggested || updated;

    function onBlur(event: FocusEvent<HTMLDivElement>) {
        if (!event.currentTarget.contains(event.relatedTarget)) presence.focus(null);
    }

    return (
        <NestedContext value>
            <div
                data-field={name}
                data-presence={editors.length > 0 ? '' : undefined}
                style={editors.length > 0 ? presenceStyle(editors[0]) : undefined}
                onFocusCapture={() => presence.focus(name)}
                onBlurCapture={onBlur}
                className={cn(
                    'relative rounded-lg outline-2 outline-offset-[6px] outline-transparent transition-[outline-color] duration-200',
                    editors.length > 0 && 'outline-(--presence)',
                    updated && 'motion-safe:animate-live-flash',
                )}
            >
                {tagged && (
                    <div className="absolute -top-2.5 end-1 z-10 flex max-w-[70%] items-center gap-1">
                        {updated && (
                            <span
                                role="status"
                                className="rounded-full bg-secondary px-2 py-0.5 text-[0.6875rem] leading-4 font-medium text-secondary-foreground shadow-xs motion-safe:animate-in motion-safe:fade-in"
                            >
                                {t('merge.updated')}
                            </span>
                        )}
                        {suggested && (
                            <span className="flex items-center gap-1 rounded-full bg-brand-soft py-0.5 ps-2 pe-0.5 text-[0.6875rem] leading-4 font-medium text-brand shadow-xs motion-safe:animate-in motion-safe:fade-in">
                                <Sparkles aria-hidden className="size-3" />
                                {t('ai.edits_suggested')}
                                <button
                                    type="button"
                                    onClick={() => marks.revert([name])}
                                    aria-label={t('ai.edits_undo_field', { field: field.label })}
                                    title={t('ai.edits_undo')}
                                    className="flex size-4 items-center justify-center rounded-full outline-none hover:bg-brand/15 focus-visible:ring-2 focus-visible:ring-ring/60"
                                >
                                    <Undo2 aria-hidden className="size-3" />
                                </button>
                            </span>
                        )}
                        <FieldEditors members={editors} />
                    </div>
                )}
                {children}
                {conflict && <Conflict field={field} conflict={conflict} marks={marks} />}
            </div>
        </NestedContext>
    );
}

export function SyncNotice({
    fields,
    marks,
    stale,
    deleted,
}: {
    fields: Field[];
    marks: FieldMarks;
    stale?: string;
    deleted?: boolean;
}) {
    const names = Object.keys(marks.conflicts);
    if (!deleted && !stale && names.length === 0) return null;
    const labels = names.map((name) => fields.find((field) => field.name === name)?.label ?? name);

    return (
        <div
            role="alert"
            className="flex flex-wrap items-start gap-x-4 gap-y-3 rounded-xl border border-notice/35 bg-notice-soft p-4 text-sm motion-safe:animate-in motion-safe:fade-in"
        >
            <TriangleAlert aria-hidden className="mt-0.5 size-4 shrink-0 text-notice" />
            <div className="min-w-0 flex-1 basis-64">
                <p className="font-medium">{deleted ? t('merge.deleted_title') : (stale ?? t('merge.banner_title'))}</p>
                <p className="mt-0.5 text-pretty text-muted-foreground">
                    {deleted
                        ? t('merge.deleted_text')
                        : names.length > 0
                          ? t('merge.banner_conflicts', { count: names.length, fields: labels.join(', ') })
                          : t('merge.banner_merged')}
                </p>
            </div>
            {!deleted && names.length > 1 && (
                <div className="flex shrink-0 flex-wrap gap-2">
                    <Button type="button" size="sm" variant="outline" onClick={() => marks.resolve(names, 'theirs')}>
                        {t('merge.use_all_theirs')}
                    </Button>
                    <Button type="button" size="sm" variant="ghost" onClick={() => marks.resolve(names, 'mine')}>
                        {t('merge.keep_all_mine')}
                    </Button>
                </div>
            )}
        </div>
    );
}
