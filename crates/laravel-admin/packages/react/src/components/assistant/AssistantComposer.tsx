import {
    assistantContextLabel,
    assistantFormContext,
    pickAssistantModel,
    sharedAssistantSelection,
    t,
} from '@laravel-admin/core';
import type { AssistantContext, AssistantShared } from '@laravel-admin/core';
import { ArrowUp, ChevronDown, FileText, PencilLine, Square } from 'lucide-react';
import { useCallback, useEffect, useImperativeHandle, useRef, useState, type KeyboardEvent, type Ref } from 'react';
import { cn } from '../../lib/utils';
import { openForm, useOpenForm } from '../form/bridge';
import { Button } from '../ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuTrigger,
} from '../ui/dropdown-menu';
import IconTooltip from '../ui/icon-tooltip';
import {
    isAssistantBusy,
    sendAssistantMessage,
    setAssistantModel,
    setAssistantShareContext,
    setAssistantShareDraft,
    stopAssistant,
    useAssistant,
} from './store';

const MAX_HEIGHT = 168;

export interface AssistantComposerHandle {
    focus: () => void;
    submit: (text: string) => void;
}

export default function AssistantComposer({
    ai,
    context,
    ref,
}: {
    ai: AssistantShared;
    context: AssistantContext;
    ref?: Ref<AssistantComposerHandle>;
}) {
    const [draft, setDraft] = useState('');
    const busy = useAssistant(isAssistantBusy);
    const shareContext = useAssistant((state) => state.shareContext);
    const shareDraft = useAssistant((state) => state.shareDraft);
    const form = useOpenForm();
    const edited = form === null ? 0 : (assistantFormContext(form.fields, form.values, form.base)?.dirty.length ?? 0);
    const chosen = useAssistant((state) => state.model);
    const model = pickAssistantModel(ai, chosen);
    const selectable = model !== null && ai.models.length > 1;
    const field = useRef<HTMLTextAreaElement>(null);

    const submit = useCallback(
        (text: string) => {
            if (text.trim() === '' || busy) return;
            const selected = sharedAssistantSelection();
            const open = shareDraft ? openForm() : null;
            const draft = open === null ? null : assistantFormContext(open.fields, open.values, open.base);
            const shared: AssistantContext = {
                ...context,
                ...(selected.length > 0 ? { selected: selected.slice(0, 100) } : {}),
                ...(draft === null ? {} : { form: draft }),
            };
            sendAssistantMessage(text, shareContext ? shared : null);
            setDraft('');
        },
        [busy, shareContext, shareDraft, context],
    );

    useImperativeHandle(ref, () => ({ focus: () => field.current?.focus(), submit }), [submit]);

    useEffect(() => {
        const element = field.current;
        if (!element) return;
        element.style.height = 'auto';
        element.style.height = `${Math.min(element.scrollHeight, MAX_HEIGHT)}px`;
    }, [draft]);

    function onKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
        if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return;
        event.preventDefault();
        submit(draft);
    }

    const label = assistantContextLabel(context);
    const sendable = draft.trim() !== '' && !busy;

    return (
        <div className="shrink-0 px-3 pb-3">
            <form
                className="flex flex-col rounded-xl border border-input bg-background shadow-xs transition-[color,box-shadow] focus-within:border-ring focus-within:ring-[3px] focus-within:ring-ring/50"
                onSubmit={(event) => {
                    event.preventDefault();
                    submit(draft);
                }}
            >
                <textarea
                    ref={field}
                    value={draft}
                    rows={1}
                    onChange={(event) => setDraft(event.target.value)}
                    onKeyDown={onKeyDown}
                    aria-label={t('ai.composer_label', { name: ai.name })}
                    placeholder={t('ai.composer_placeholder')}
                    className="max-h-42 min-h-10 w-full resize-none bg-transparent px-3 pt-2.5 pb-1 text-base outline-none placeholder:text-muted-foreground md:text-sm"
                />
                <div className="flex items-center gap-2 p-1.5 ps-2">
                    <IconTooltip label={shareContext ? t('ai.context_on') : t('ai.context_off')}>
                        <button
                            type="button"
                            aria-pressed={shareContext}
                            aria-label={t('ai.context_share', { page: label })}
                            onClick={() => setAssistantShareContext(!shareContext)}
                            className={cn(
                                'flex h-6 min-w-0 items-center gap-1.5 rounded-md border px-1.5 text-xs transition-colors outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50',
                                shareContext
                                    ? 'border-transparent bg-secondary text-secondary-foreground hover:bg-secondary/80'
                                    : 'border-dashed text-muted-foreground line-through hover:text-foreground',
                            )}
                        >
                            <FileText aria-hidden className="size-3 shrink-0" />
                            <span className="truncate">{label}</span>
                        </button>
                    </IconTooltip>
                    {form !== null && shareContext && (
                        <IconTooltip label={shareDraft ? t('ai.draft_on') : t('ai.draft_off')}>
                            <button
                                type="button"
                                aria-pressed={shareDraft}
                                aria-label={t('ai.draft_share')}
                                onClick={() => setAssistantShareDraft(!shareDraft)}
                                className={cn(
                                    'flex h-6 shrink-0 items-center gap-1.5 rounded-md border px-1.5 text-xs transition-colors outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50',
                                    shareDraft
                                        ? 'border-transparent bg-secondary text-secondary-foreground hover:bg-secondary/80'
                                        : 'border-dashed text-muted-foreground line-through hover:text-foreground',
                                )}
                            >
                                <PencilLine aria-hidden className="size-3 shrink-0" />
                                <span>
                                    {edited > 0 ? t('ai.draft_edited', { count: edited }) : t('ai.draft_label')}
                                </span>
                            </button>
                        </IconTooltip>
                    )}
                    <span className="flex-1" />
                    {selectable && (
                        <DropdownMenu>
                            <DropdownMenuTrigger
                                aria-label={t('ai.model_select', { model: model.label })}
                                className="flex h-6 max-w-[45%] min-w-0 shrink-0 items-center gap-1 rounded-md px-1.5 text-xs text-muted-foreground transition-colors outline-none hover:bg-accent hover:text-accent-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 data-[state=open]:bg-accent data-[state=open]:text-accent-foreground"
                            >
                                <span className="truncate">{model.label}</span>
                                <ChevronDown aria-hidden className="size-3 shrink-0 opacity-70" />
                            </DropdownMenuTrigger>
                            <DropdownMenuContent
                                align="end"
                                side="top"
                                className="max-h-80 w-64"
                                onCloseAutoFocus={(event) => {
                                    event.preventDefault();
                                    field.current?.focus();
                                }}
                            >
                                <DropdownMenuRadioGroup value={model.id} onValueChange={setAssistantModel}>
                                    {ai.models.map((option) => (
                                        <DropdownMenuRadioItem
                                            key={option.id}
                                            value={option.id}
                                            className="items-start [&>span:first-child]:top-[9px]"
                                        >
                                            <span className="flex min-w-0 flex-col gap-0.5">
                                                <span className="truncate">{option.label}</span>
                                                {option.description && (
                                                    <span className="text-xs text-muted-foreground">
                                                        {option.description}
                                                    </span>
                                                )}
                                            </span>
                                        </DropdownMenuRadioItem>
                                    ))}
                                </DropdownMenuRadioGroup>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    )}
                    {busy ? (
                        <Button
                            type="button"
                            size="icon-sm"
                            className="size-7 rounded-lg"
                            aria-label={t('ai.stop')}
                            title={t('ai.stop')}
                            onClick={stopAssistant}
                        >
                            <Square aria-hidden className="size-3 fill-current" />
                        </Button>
                    ) : (
                        <Button
                            type="submit"
                            size="icon-sm"
                            className="size-7 rounded-lg"
                            disabled={!sendable}
                            aria-label={t('ai.send')}
                            title={t('ai.send')}
                        >
                            <ArrowUp aria-hidden />
                        </Button>
                    )}
                </div>
            </form>
        </div>
    );
}
