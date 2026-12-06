import { assistantCallDetails, assistantCallLabel, t } from '@laravel-admin/core';
import type { AssistantCall as Call, AssistantCallDetail } from '@laravel-admin/core';
import { Ban, Check, ChevronRight, CircleAlert, Loader2, PauseCircle, ShieldAlert, ShieldCheck } from 'lucide-react';
import { memo, useId, useState } from 'react';
import { cn } from '../../lib/utils';
import { Button } from '../ui/button';
import AssistantEdits from './AssistantEdits';
import AssistantRecords from './AssistantRecords';
import AssistantWidget from './AssistantWidget';
import { decideAssistant } from './store';

const MAX_DETAILS = 8;

function Details({ details }: { details: AssistantCallDetail[] }) {
    if (details.length === 0) return null;
    const shown = details.slice(0, MAX_DETAILS);
    const hidden = details.length - shown.length;
    return (
        <dl className="grid grid-cols-[minmax(0,auto)_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs">
            {shown.map((detail) => (
                <div key={detail.label} className="contents">
                    <dt className="truncate text-muted-foreground">{detail.label}</dt>
                    <dd className="line-clamp-3 break-words" title={detail.value}>
                        {detail.value}
                    </dd>
                </div>
            ))}
            {hidden > 0 && (
                <div className="col-span-2 text-muted-foreground">{t('ai.more_fields', { count: hidden })}</div>
            )}
        </dl>
    );
}

function Approval({ call }: { call: Call }) {
    const destructive = call.effect === 'destructive';
    const label = assistantCallLabel(call);
    const Mark = destructive ? ShieldAlert : ShieldCheck;

    return (
        <div
            role="group"
            aria-label={t('ai.approval_named', { action: label })}
            className={cn(
                'flex flex-col gap-3 rounded-lg border bg-background p-3 shadow-xs',
                destructive && 'border-destructive/40',
            )}
        >
            <div className="flex items-start gap-2">
                <Mark
                    aria-hidden
                    className={cn('mt-0.5 size-4 shrink-0', destructive ? 'text-destructive' : 'text-muted-foreground')}
                />
                <div className="flex min-w-0 flex-col gap-0.5">
                    <p className="text-sm font-medium break-words">{label}</p>
                    <p className="text-xs text-muted-foreground">
                        {destructive ? t('ai.approval_destructive') : t('ai.approval_hint')}
                    </p>
                </div>
            </div>
            <Details details={assistantCallDetails(call)} />
            {call.decision === undefined ? (
                <div className="flex gap-2">
                    <Button
                        size="sm"
                        variant={destructive ? 'destructive' : 'default'}
                        className="flex-1"
                        onClick={() => decideAssistant(call.id, 'approve')}
                    >
                        {t('ai.approve')}
                    </Button>
                    <Button
                        size="sm"
                        variant="outline"
                        className="flex-1"
                        onClick={() => decideAssistant(call.id, 'reject')}
                    >
                        {t('ai.reject')}
                    </Button>
                </div>
            ) : (
                <p className="text-xs text-muted-foreground">
                    {call.decision === 'approve' ? t('ai.approved_waiting') : t('ai.rejected_waiting')}
                </p>
            )}
        </div>
    );
}

function StatusMark({ call, busy }: { call: Call; busy: boolean }) {
    const className = 'size-3.5 shrink-0';
    if (call.status === 'done') return <Check aria-hidden className={cn(className, 'text-muted-foreground')} />;
    if (call.status === 'error') return <CircleAlert aria-hidden className={cn(className, 'text-destructive')} />;
    if (call.status === 'declined') return <Ban aria-hidden className={cn(className, 'text-muted-foreground')} />;
    if (!busy) return <PauseCircle aria-hidden className={cn(className, 'text-muted-foreground')} />;
    return (
        <Loader2
            aria-hidden
            className={cn(className, 'animate-spin text-muted-foreground motion-reduce:animate-none')}
        />
    );
}

function statusText(call: Call, busy: boolean): string {
    if (call.status === 'done') return t('ai.status_done');
    if (call.status === 'error') return t('ai.status_error');
    if (call.status === 'declined') return t('ai.status_declined');
    return busy ? t('ai.status_running') : t('ai.status_paused');
}

function Activity({ call, busy }: { call: Call; busy: boolean }) {
    const [open, setOpen] = useState(false);
    const region = useId();
    const details = assistantCallDetails(call);
    const expandable = details.length > 0 || Boolean(call.preview) || Boolean(call.summary);
    const label = assistantCallLabel(call);
    const line = (
        <>
            <StatusMark call={call} busy={busy} />
            <span className={cn('min-w-0 truncate', call.status === 'declined' && 'line-through')}>{label}</span>
            <span className="sr-only">{statusText(call, busy)}</span>
            {call.summary && call.status !== 'error' && (
                <span className="shrink-0 text-muted-foreground/80">· {call.summary}</span>
            )}
        </>
    );

    return (
        <div className="flex flex-col gap-1.5">
            {expandable ? (
                <button
                    type="button"
                    aria-expanded={open}
                    aria-controls={region}
                    onClick={() => setOpen((current) => !current)}
                    className="group flex max-w-full items-center gap-1.5 self-start rounded-md py-0.5 text-start text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50"
                >
                    {line}
                    <ChevronRight
                        aria-hidden
                        className={cn(
                            'size-3 shrink-0 opacity-0 transition-[opacity,rotate] group-hover:opacity-100 group-focus-visible:opacity-100 rtl:-scale-x-100',
                            open && 'rotate-90 opacity-100 rtl:-rotate-90',
                        )}
                    />
                </button>
            ) : (
                <div className="flex max-w-full items-center gap-1.5 py-0.5 text-xs text-muted-foreground">{line}</div>
            )}
            {call.status === 'error' && call.summary && <p className="ps-5 text-xs text-destructive">{call.summary}</p>}
            {open && (
                <div id={region} className="ms-1.5 flex flex-col gap-2 border-s ps-3.5">
                    <Details details={details} />
                    {call.preview && (
                        <pre className="max-h-48 overflow-auto rounded-md bg-muted p-2 font-mono text-[0.7rem] leading-relaxed whitespace-pre-wrap">
                            {call.preview}
                        </pre>
                    )}
                </div>
            )}
            {call.status === 'done' && <View call={call} />}
        </div>
    );
}

function View({ call }: { call: Call }) {
    const view = call.view;
    if (!view) return null;
    if (view.kind === 'edits') return <AssistantEdits call={call.id} view={view} />;
    if (view.kind === 'widget') return <AssistantWidget view={view} />;
    return <AssistantRecords view={view} />;
}

function AssistantCall({ call, busy, awaiting }: { call: Call; busy: boolean; awaiting: boolean }) {
    if (awaiting && call.needsApproval && call.status === 'pending') return <Approval call={call} />;
    return <Activity call={call} busy={busy} />;
}

export default memo(AssistantCall);
