import { Link } from '@inertiajs/react';
import { suggestedChanges, suggestsFor, t } from '@laravel-admin/core';
import type { AssistantEditsView, SuggestedChange } from '@laravel-admin/core';
import { ArrowRight, ArrowUpRight, Check, Sparkles, Undo2 } from 'lucide-react';
import { memo, useId, useState } from 'react';
import { cn } from '../../lib/utils';
import { baselineOf, useOpenForm } from '../form/bridge';
import { Button } from '../ui/button';
import { Checkbox } from '../ui/checkbox';

function Change({
    change,
    connected,
    applied,
    picked,
    onPick,
}: {
    change: SuggestedChange;
    connected: boolean;
    applied: boolean;
    picked: boolean;
    onPick: (picked: boolean) => void;
}) {
    const id = useId();
    const selectable = connected && change.applicable && !change.unchanged;
    const note = !connected
        ? null
        : !change.applicable
          ? t('ai.edits_unavailable')
          : applied
            ? t('ai.edits_applied')
            : change.unchanged
              ? t('ai.edits_same')
              : change.drifted
                ? t('ai.edits_drifted')
                : null;

    return (
        <li className="flex items-start gap-2.5 px-3 py-2">
            {connected &&
                (selectable ? (
                    <Checkbox
                        id={id}
                        checked={picked}
                        onCheckedChange={(checked) => onPick(checked === true)}
                        className="mt-0.5"
                    />
                ) : (
                    <span className="mt-0.5 flex size-4 shrink-0 items-center justify-center">
                        {change.unchanged && <Check aria-hidden className="size-3.5 text-muted-foreground" />}
                    </span>
                ))}
            <div className={cn('flex min-w-0 flex-1 flex-col gap-0.5', connected && !selectable && 'opacity-70')}>
                <div className="flex items-baseline gap-2">
                    <label htmlFor={selectable ? id : undefined} className="min-w-0 truncate text-xs font-medium">
                        {change.label}
                    </label>
                    {note && (
                        <span
                            className={cn(
                                'shrink-0 text-[0.6875rem]',
                                change.drifted && !change.unchanged ? 'text-notice' : 'text-muted-foreground',
                            )}
                        >
                            {note}
                        </span>
                    )}
                </div>
                <p className="flex min-w-0 flex-wrap items-baseline gap-x-1.5 text-xs">
                    {connected && !change.unchanged && change.applicable && (
                        <>
                            <span className="max-w-full break-words text-muted-foreground line-through decoration-muted-foreground/50">
                                {change.from}
                            </span>
                            <ArrowRight
                                aria-hidden
                                className="size-3 shrink-0 self-center text-muted-foreground rtl:-scale-x-100"
                            />
                            <span className="sr-only">{t('ai.edits_becomes')}</span>
                        </>
                    )}
                    <span className="max-w-full break-words">{change.to}</span>
                </p>
            </div>
        </li>
    );
}

function AssistantEdits({ call, view }: { call: string; view: AssistantEditsView }) {
    const open = useOpenForm();
    const form = open !== null && suggestsFor(view, open.subject) ? open : null;
    const connected = form !== null;
    const [choices, setChoices] = useState<Record<string, boolean>>({});
    const changes = suggestedChanges(view, form?.fields ?? [], form?.values ?? {}, baselineOf(call));
    const isPicked = (change: SuggestedChange) => choices[change.name] ?? !change.drifted;
    const ready = changes.filter((change) => connected && change.applicable && !change.unchanged && isPicked(change));
    const applied = changes
        .filter((change) => change.unchanged && form?.suggested.has(change.name))
        .map((change) => change.name);
    const subject = view.title ? `${view.resourceLabel} · ${view.title}` : view.resourceLabel;

    return (
        <section aria-label={t('ai.edits_title')} className="overflow-hidden rounded-lg border bg-background shadow-xs">
            <header className="flex flex-col gap-1 border-b px-3 py-2">
                <div className="flex items-center gap-2">
                    <Sparkles aria-hidden className="size-3.5 shrink-0 text-brand" />
                    <h3 className="min-w-0 flex-1 truncate text-xs font-medium">{t('ai.edits_title')}</h3>
                    <span className="max-w-[50%] shrink-0 truncate text-xs text-muted-foreground">{subject}</span>
                </div>
                {view.note && <p className="text-xs text-pretty text-muted-foreground">{view.note}</p>}
            </header>
            <ul className="divide-y">
                {changes.map((change) => (
                    <Change
                        key={change.name}
                        change={change}
                        connected={connected}
                        applied={applied.includes(change.name)}
                        picked={isPicked(change)}
                        onPick={(picked) => setChoices((current) => ({ ...current, [change.name]: picked }))}
                    />
                ))}
            </ul>
            <footer className="flex flex-wrap items-center gap-2 border-t bg-muted/40 px-3 py-2">
                {form !== null ? (
                    <>
                        {ready.length > 0 && (
                            <Button
                                size="xs"
                                onClick={() =>
                                    form.apply(Object.fromEntries(ready.map((change) => [change.name, change.value])))
                                }
                            >
                                {t('ai.edits_apply', { count: ready.length })}
                            </Button>
                        )}
                        {applied.length > 0 && (
                            <Button size="xs" variant="outline" onClick={() => form.revert(applied)}>
                                <Undo2 aria-hidden />
                                {t('ai.edits_undo')}
                            </Button>
                        )}
                        <p className="min-w-0 flex-1 text-[0.6875rem] text-pretty text-muted-foreground" role="status">
                            {applied.length > 0
                                ? t('ai.edits_unsaved')
                                : ready.length > 0
                                  ? t('ai.edits_hint')
                                  : t('ai.edits_nothing')}
                        </p>
                    </>
                ) : (
                    <>
                        <Button size="xs" variant="outline" asChild>
                            <Link href={view.url}>
                                {t('ai.edits_open')}
                                <ArrowUpRight aria-hidden className="rtl:-scale-x-100" />
                            </Link>
                        </Button>
                        <p className="min-w-0 flex-1 text-[0.6875rem] text-pretty text-muted-foreground">
                            {t('ai.edits_open_hint')}
                        </p>
                    </>
                )}
            </footer>
        </section>
    );
}

export default memo(AssistantEdits);
