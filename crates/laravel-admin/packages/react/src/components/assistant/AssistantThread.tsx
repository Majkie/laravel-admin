import { pendingAssistantCalls, t } from '@laravel-admin/core';
import type { AssistantContext, AssistantMessage, AssistantShared } from '@laravel-admin/core';
import { ArrowDown, Sparkles } from 'lucide-react';
import { memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { cn } from '../../lib/utils';
import { Button } from '../ui/button';
import { Skeleton } from '../ui/skeleton';
import AssistantCall from './AssistantCall';
import AssistantMarkdown from './AssistantMarkdown';
import {
    canRetryAssistant,
    decideAllAssistant,
    isAssistantBusy,
    resumeAssistant,
    retryAssistant,
    useAssistant,
} from './store';

const STICK_DISTANCE = 72;

const Message = memo(function Message({
    message,
    busy,
    awaiting,
}: {
    message: AssistantMessage;
    busy: boolean;
    awaiting: boolean;
}) {
    if (message.role === 'user') {
        return (
            <div className="flex justify-end">
                <div className="max-w-[88%] rounded-2xl rounded-ee-sm bg-secondary px-3.5 py-2 text-sm break-words whitespace-pre-wrap text-secondary-foreground">
                    {message.text}
                </div>
            </div>
        );
    }
    return (
        <div className="flex flex-col gap-2.5">
            {message.text !== '' && <AssistantMarkdown source={message.text} />}
            {message.calls.map((call) => (
                <AssistantCall key={call.id} call={call} busy={busy} awaiting={awaiting} />
            ))}
            {message.stopped && <p className="text-xs text-muted-foreground">{t('ai.stopped')}</p>}
        </div>
    );
});

function Thinking() {
    return (
        <div className="flex items-center gap-2 text-xs text-muted-foreground" aria-hidden>
            <span className="flex gap-1">
                {[0, 1, 2].map((dot) => (
                    <span
                        key={dot}
                        className="size-1.5 animate-pulse rounded-full bg-muted-foreground/70 motion-reduce:animate-none"
                        style={{ animationDelay: `${dot * 160}ms` }}
                    />
                ))}
            </span>
            {t('ai.thinking')}
        </div>
    );
}

function Notice({ children, action, onAction }: { children: string; action?: string; onAction?: () => void }) {
    return (
        <div className="flex items-center gap-3 rounded-lg border bg-background px-3 py-2 text-xs text-muted-foreground">
            <p className="min-w-0 flex-1">{children}</p>
            {action && (
                <Button size="xs" variant="outline" onClick={onAction}>
                    {action}
                </Button>
            )}
        </div>
    );
}

function suggestionsFor(ai: AssistantShared, context: AssistantContext): string[] {
    if (ai.suggestions.length > 0) return ai.suggestions.slice(0, 4);
    const prompts = [t('ai.suggest_overview')];
    if (context.recordKey) prompts.unshift(t('ai.suggest_record'));
    else if (context.resourceLabel) prompts.unshift(t('ai.suggest_list', { subject: context.resourceLabel }));
    return prompts;
}

function Welcome({
    ai,
    context,
    onSuggest,
}: {
    ai: AssistantShared;
    context: AssistantContext;
    onSuggest: (prompt: string) => void;
}) {
    return (
        <div className="flex flex-1 flex-col justify-center gap-5 px-1 py-6">
            <div className="flex flex-col gap-2">
                <span className="flex size-9 items-center justify-center rounded-xl bg-brand-soft text-brand">
                    <Sparkles aria-hidden className="size-4.5" />
                </span>
                <h3 className="text-base font-semibold text-foreground">{t('ai.welcome_title')}</h3>
                <p className="text-sm text-pretty text-muted-foreground">
                    {ai.readOnly ? t('ai.welcome_read_only') : t('ai.welcome_text')}
                </p>
            </div>
            <ul className="flex flex-col gap-1.5">
                {suggestionsFor(ai, context).map((prompt) => (
                    <li key={prompt}>
                        <button
                            type="button"
                            onClick={() => onSuggest(prompt)}
                            className="w-full rounded-lg border bg-background px-3 py-2 text-start text-sm text-foreground shadow-xs transition-colors outline-none hover:bg-accent focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
                        >
                            {prompt}
                        </button>
                    </li>
                ))}
            </ul>
        </div>
    );
}

function announcement(phase: string, awaiting: number, failed: boolean): string {
    if (failed) return t('ai.announce_error');
    if (awaiting > 0) return t('ai.announce_approval', { count: awaiting });
    if (phase === 'sending' || phase === 'streaming') return t('ai.announce_replying');
    return '';
}

export default function AssistantThread({
    ai,
    context,
    onSuggest,
}: {
    ai: AssistantShared;
    context: AssistantContext;
    onSuggest: (prompt: string) => void;
}) {
    const messages = useAssistant((state) => state.messages);
    const phase = useAssistant((state) => state.phase);
    const stop = useAssistant((state) => state.stop);
    const error = useAssistant((state) => state.error);
    const busy = useAssistant(isAssistantBusy);
    const scroller = useRef<HTMLDivElement>(null);
    const stick = useRef(true);
    const [away, setAway] = useState(false);

    const toBottom = useCallback((smooth: boolean) => {
        const element = scroller.current;
        if (!element) return;
        element.scrollTo({ top: element.scrollHeight, behavior: smooth ? 'smooth' : 'auto' });
    }, []);

    const last = messages[messages.length - 1];
    useLayoutEffect(() => {
        if (last?.role === 'user') stick.current = true;
        if (stick.current) toBottom(false);
    }, [messages, last, phase, error, toBottom]);

    useEffect(() => {
        const element = scroller.current;
        if (!element) return;
        const measure = () => {
            const distance = element.scrollHeight - element.scrollTop - element.clientHeight;
            stick.current = distance < STICK_DISTANCE;
            setAway(!stick.current);
        };
        element.addEventListener('scroll', measure, { passive: true });
        const grown = new ResizeObserver(() => {
            if (stick.current) toBottom(false);
        });
        for (const child of element.children) grown.observe(child);
        return () => {
            element.removeEventListener('scroll', measure);
            grown.disconnect();
        };
    }, [toBottom, phase === 'loading', messages.length === 0]);

    const awaiting = phase === 'awaiting';
    const undecided = awaiting
        ? pendingAssistantCalls(messages).filter((call) => call.needsApproval && call.decision === undefined).length
        : 0;
    const waiting = phase === 'sending' || (phase === 'streaming' && !(last?.role === 'assistant' && last.streaming));

    return (
        <div className="relative flex min-h-0 flex-1 flex-col">
            <div ref={scroller} className="flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-contain px-4 py-4">
                {phase === 'loading' ? (
                    <div className="flex flex-col gap-3" role="status" aria-label={t('common.loading')}>
                        <Skeleton className="ms-auto h-9 w-2/3 rounded-2xl" />
                        <Skeleton className="h-4 w-full" />
                        <Skeleton className="h-4 w-5/6" />
                        <Skeleton className="h-4 w-1/2" />
                    </div>
                ) : messages.length === 0 && error === null ? (
                    <Welcome ai={ai} context={context} onSuggest={onSuggest} />
                ) : (
                    <div className="flex flex-col gap-5" role="log" aria-label={t('ai.conversation')}>
                        {messages.map((message, index) => {
                            const active = index === messages.length - 1;
                            return (
                                <Message
                                    key={index}
                                    message={message}
                                    busy={active && busy}
                                    awaiting={active && awaiting}
                                />
                            );
                        })}
                        {waiting && <Thinking />}
                        {undecided > 1 && (
                            <div className="flex items-center gap-2 text-xs text-muted-foreground">
                                <p className="min-w-0 flex-1">{t('ai.approvals_pending', { count: undecided })}</p>
                                <Button size="xs" variant="outline" onClick={() => decideAllAssistant('approve')}>
                                    {t('ai.approve_all')}
                                </Button>
                                <Button size="xs" variant="ghost" onClick={() => decideAllAssistant('reject')}>
                                    {t('ai.reject_all')}
                                </Button>
                            </div>
                        )}
                        {error === null && !busy && (stop === 'limit' || stop === 'tools') && (
                            <Notice action={t('ai.continue')} onAction={resumeAssistant}>
                                {t('ai.notice_limit')}
                            </Notice>
                        )}
                        {error === null && !busy && stop === 'max_tokens' && (
                            <Notice action={t('ai.continue')} onAction={() => onSuggest(t('ai.continue'))}>
                                {t('ai.notice_cut_off')}
                            </Notice>
                        )}
                        {error === null && stop === 'refusal' && <Notice>{t('ai.notice_refusal')}</Notice>}
                        {error !== null && (
                            <div
                                role="alert"
                                className="flex items-center gap-3 rounded-lg border border-destructive/30 bg-admin-danger-soft px-3 py-2 text-xs"
                            >
                                <p className="min-w-0 flex-1 break-words text-foreground">{error.message}</p>
                                {canRetryAssistant() && (
                                    <Button size="xs" variant="outline" onClick={retryAssistant}>
                                        {t('common.try_again')}
                                    </Button>
                                )}
                            </div>
                        )}
                    </div>
                )}
            </div>
            <Button
                variant="outline"
                size="icon-sm"
                aria-label={t('ai.scroll_latest')}
                tabIndex={away ? 0 : -1}
                onClick={() => {
                    stick.current = true;
                    toBottom(true);
                }}
                className={cn(
                    'absolute bottom-2 left-1/2 -translate-x-1/2 rounded-full bg-background shadow-md transition-[opacity,translate] dark:bg-background',
                    away ? 'opacity-100' : 'pointer-events-none translate-y-2 opacity-0',
                )}
            >
                <ArrowDown aria-hidden />
            </Button>
            <p className="sr-only" role="status" aria-live="polite">
                {announcement(phase, undecided, error !== null)}
            </p>
        </div>
    );
}
