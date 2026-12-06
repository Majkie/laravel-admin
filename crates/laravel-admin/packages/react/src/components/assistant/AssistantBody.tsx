import { usePage } from '@inertiajs/react';
import { assistantContext, sharedAssistantSelection, t } from '@laravel-admin/core';
import type { AssistantShared } from '@laravel-admin/core';
import { Sparkles, SquarePen, X } from 'lucide-react';
import { useEffect, useMemo, useRef, type KeyboardEvent } from 'react';
import { Button } from '../ui/button';
import AssistantComposer, { type AssistantComposerHandle } from './AssistantComposer';
import AssistantHistory from './AssistantHistory';
import AssistantThread from './AssistantThread';
import {
    ASSISTANT_TITLE_ID,
    ASSISTANT_TRIGGER_ID,
    isAssistantBusy,
    setAssistantOpen,
    startAssistantConversation,
    stopAssistant,
    useAssistant,
} from './store';

export default function AssistantBody({ ai }: { ai: AssistantShared }) {
    const page = usePage();
    const open = useAssistant((state) => state.open);
    const title = useAssistant((state) => state.title);
    const busy = useAssistant(isAssistantBusy);
    const empty = useAssistant((state) => state.messages.length === 0);
    const composer = useRef<AssistantComposerHandle>(null);
    const context = useMemo(
        () => assistantContext(page.url, page.props as Record<string, unknown>, sharedAssistantSelection()),
        [page.url, page.props],
    );

    useEffect(() => {
        if (open) composer.current?.focus();
    }, [open]);

    function close() {
        setAssistantOpen(false);
        document.getElementById(ASSISTANT_TRIGGER_ID)?.focus();
    }

    function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
        if (event.key !== 'Escape' || event.defaultPrevented) return;
        event.preventDefault();
        if (busy) stopAssistant();
        else close();
    }

    return (
        <div className="flex h-full min-h-0 flex-col" onKeyDown={onKeyDown}>
            <header className="flex h-13 shrink-0 items-center gap-1 border-b ps-4 pe-2">
                <Sparkles aria-hidden className="size-4 shrink-0 text-brand" />
                <h2 id={ASSISTANT_TITLE_ID} className="min-w-0 flex-1 truncate ps-1.5 text-sm font-semibold">
                    {title ?? ai.name}
                </h2>
                <Button
                    variant="ghost"
                    size="icon-sm"
                    className="size-7 text-muted-foreground"
                    disabled={empty && !busy}
                    aria-label={t('ai.new_chat')}
                    title={t('ai.new_chat')}
                    onClick={() => {
                        startAssistantConversation();
                        composer.current?.focus();
                    }}
                >
                    <SquarePen aria-hidden />
                </Button>
                <AssistantHistory />
                <Button
                    variant="ghost"
                    size="icon-sm"
                    className="size-7 text-muted-foreground"
                    aria-label={t('ai.close')}
                    title={t('ai.close')}
                    onClick={close}
                >
                    <X aria-hidden />
                </Button>
            </header>
            <AssistantThread ai={ai} context={context} onSuggest={(prompt) => composer.current?.submit(prompt)} />
            <AssistantComposer ref={composer} ai={ai} context={context} />
        </div>
    );
}
