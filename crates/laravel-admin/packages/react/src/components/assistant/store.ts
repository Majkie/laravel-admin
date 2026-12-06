import { router } from '@inertiajs/react';
import {
    applyAssistantEvent,
    assistantDecisions,
    clampAssistantWidth,
    createAssistantEventParser,
    csrfHeaders,
    decideAssistantCall,
    markAssistantCallsRunning,
    pendingAssistantCalls,
    settleAssistantReply,
    t,
} from '@laravel-admin/core';
import type {
    AssistantContext,
    AssistantConversation,
    AssistantConversationSummary,
    AssistantDecision,
    AssistantEvent,
    AssistantMessage,
    AssistantShared,
    AssistantStop,
} from '@laravel-admin/core';
import { useSyncExternalStore } from 'react';
import { rememberBaseline } from '../form/bridge';

export type AssistantPhase = 'idle' | 'loading' | 'sending' | 'streaming' | 'awaiting';

export interface AssistantFailure {
    message: string;
    code?: string;
}

export interface AssistantState {
    open: boolean;
    width: number;
    shareContext: boolean;
    shareDraft: boolean;
    model: string | null;
    conversationId: string | null;
    title: string | null;
    messages: AssistantMessage[];
    phase: AssistantPhase;
    stop: AssistantStop | null;
    error: AssistantFailure | null;
    history: AssistantConversationSummary[] | null;
}

export const ASSISTANT_PANEL_ID = 'admin-assistant';
export const ASSISTANT_TRIGGER_ID = 'admin-assistant-trigger';
export const ASSISTANT_TITLE_ID = 'admin-assistant-title';

const DEFAULT_WIDTH = 416;

const initial: AssistantState = {
    open: false,
    width: DEFAULT_WIDTH,
    shareContext: true,
    shareDraft: true,
    model: null,
    conversationId: null,
    title: null,
    messages: [],
    phase: 'idle',
    stop: null,
    error: null,
    history: null,
};

let state = initial;
let endpoint: string | null = null;
let scope: string | null = null;
let controller: AbortController | null = null;
let lastRequest: Record<string, unknown> | null = null;
let pendingText = '';
let frame = 0;
let restored = false;

const listeners = new Set<() => void>();

function set(patch: Partial<AssistantState>) {
    state = { ...state, ...patch };
    for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
    listeners.add(listener);
    return () => listeners.delete(listener);
}

export function useAssistant<T>(select: (state: AssistantState) => T): T {
    return useSyncExternalStore(
        subscribe,
        () => select(state),
        () => select(initial),
    );
}

function storageKey(): string | null {
    return scope === null ? null : `laravel-admin:assistant:${scope}`;
}

function persist() {
    const key = storageKey();
    if (key === null) return;
    try {
        window.localStorage.setItem(
            key,
            JSON.stringify({
                open: state.open,
                width: state.width,
                shareContext: state.shareContext,
                shareDraft: state.shareDraft,
                model: state.model,
                conversationId: state.conversationId,
            }),
        );
    } catch {
        return;
    }
}

function stored(): Partial<AssistantState> {
    const key = storageKey();
    if (key === null) return {};
    try {
        const saved: unknown = JSON.parse(window.localStorage.getItem(key) ?? 'null');
        if (saved === null || typeof saved !== 'object') return {};
        const value = saved as Record<string, unknown>;
        return {
            open: value.open === true,
            width:
                typeof value.width === 'number' ? clampAssistantWidth(value.width, window.innerWidth) : DEFAULT_WIDTH,
            shareContext: value.shareContext !== false,
            shareDraft: value.shareDraft !== false,
            model: typeof value.model === 'string' ? value.model : null,
            conversationId: typeof value.conversationId === 'string' ? value.conversationId : null,
        };
    } catch {
        return {};
    }
}

export function configureAssistant(ai: AssistantShared, panelScope: string) {
    endpoint = ai.url;
    if (scope === panelScope) return;
    controller?.abort();
    scope = panelScope;
    restored = false;
    lastRequest = null;
    state = { ...initial, ...stored() };
    for (const listener of listeners) listener();
    if (state.open) restore();
}

function restore() {
    if (restored) return;
    restored = true;
    if (state.conversationId !== null && state.messages.length === 0)
        void openAssistantConversation(state.conversationId);
}

export function setAssistantOpen(open: boolean) {
    if (state.open === open) return;
    set({ open });
    persist();
    if (open) restore();
}

export function toggleAssistant() {
    setAssistantOpen(!state.open);
}

export function setAssistantWidth(width: number, commit: boolean) {
    set({ width: clampAssistantWidth(width, window.innerWidth) });
    if (commit) persist();
}

export function setAssistantShareContext(shareContext: boolean) {
    set({ shareContext });
    persist();
}

export function setAssistantShareDraft(shareDraft: boolean) {
    set({ shareDraft });
    persist();
}

export function setAssistantModel(model: string) {
    set({ model });
    persist();
}

function flushText() {
    if (frame !== 0) {
        window.cancelAnimationFrame(frame);
        frame = 0;
    }
    if (pendingText === '') return;
    const delta = pendingText;
    pendingText = '';
    set({ messages: applyAssistantEvent(state.messages, { type: 'text', delta }) });
}

function queueText(delta: string) {
    pendingText += delta;
    if (frame === 0) frame = window.requestAnimationFrame(flushText);
}

async function failureOf(response: Response): Promise<AssistantFailure> {
    const fallback = { message: t(response.status === 419 ? 'ai.error_expired' : 'ai.error_generic') };
    try {
        const body: unknown = await response.json();
        if (body === null || typeof body !== 'object') return fallback;
        const { message, code } = body as { message?: unknown; code?: unknown };
        if (typeof message !== 'string' || message === '') return fallback;
        return { message, code: typeof code === 'string' ? code : undefined };
    } catch {
        return fallback;
    }
}

interface Streamed {
    stop: AssistantStop | null;
    wrote: boolean;
}

async function stream(body: Record<string, unknown>, signal: AbortSignal): Promise<Streamed> {
    const outcome: Streamed = { stop: null, wrote: false };
    const response = await fetch(`${endpoint}/chat`, {
        method: 'POST',
        credentials: 'same-origin',
        signal,
        headers: {
            Accept: 'text/event-stream',
            'Content-Type': 'application/json',
            'X-Requested-With': 'XMLHttpRequest',
            ...csrfHeaders(),
        },
        body: JSON.stringify(state.model === null ? body : { ...body, model: state.model }),
    });
    if (!response.ok || response.body === null) {
        set({ error: await failureOf(response), messages: settleAssistantReply(state.messages, false) });
        return outcome;
    }

    let failed = false;
    const parser = createAssistantEventParser((event: AssistantEvent) => {
        if (event.type === 'text') {
            if (state.phase !== 'streaming') set({ phase: 'streaming' });
            queueText(event.delta);
            return;
        }
        flushText();
        if (event.type === 'start') {
            set({ conversationId: event.conversation.id, title: event.conversation.title });
            lastRequest = { conversation: event.conversation.id };
            persist();
            return;
        }
        if (event.type === 'error') {
            failed = true;
            set({
                error: { message: event.message, code: event.code },
                messages: settleAssistantReply(state.messages, false),
            });
            return;
        }
        if (event.type === 'tool' && event.wrote) outcome.wrote = true;
        if (event.type === 'tool' && event.view?.kind === 'edits') rememberBaseline(event.id, event.view);
        if (event.type === 'done') outcome.stop = event.stop;
        set({ messages: applyAssistantEvent(state.messages, event), phase: 'streaming' });
    });

    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        parser.push(decoder.decode(value, { stream: true }));
    }
    flushText();
    if (outcome.stop === null && !failed) {
        set({ error: { message: t('ai.error_interrupted') }, messages: settleAssistantReply(state.messages, false) });
    }
    return outcome;
}

async function run(body: Record<string, unknown>) {
    if (endpoint === null) return;
    controller?.abort();
    const current = new AbortController();
    controller = current;
    lastRequest = body;
    let request: Record<string, unknown> | null = body;
    let wrote = false;

    try {
        while (request !== null) {
            set({ phase: 'sending', error: null, stop: null });
            const outcome = await stream(request, current.signal);
            wrote = wrote || outcome.wrote;
            if (outcome.stop === null) {
                set({ phase: 'idle' });
                break;
            }
            lastRequest = null;
            if (outcome.stop === 'tools') {
                set({ messages: markAssistantCallsRunning(state.messages) });
                request = { conversation: state.conversationId };
                lastRequest = request;
                continue;
            }
            set({ phase: outcome.stop === 'approval' ? 'awaiting' : 'idle', stop: outcome.stop });
            request = null;
        }
    } catch {
        flushText();
        if (current.signal.aborted) {
            if (controller === current) {
                set({ phase: 'idle', messages: settleAssistantReply(state.messages, true) });
            }
        } else {
            set({
                phase: 'idle',
                error: { message: t('ai.error_network') },
                messages: settleAssistantReply(state.messages, false),
            });
        }
    } finally {
        if (controller === current) controller = null;
        if (wrote) router.reload();
    }
}

export function sendAssistantMessage(text: string, context: AssistantContext | null) {
    const message = text.trim();
    if (message === '' || isAssistantBusy(state)) return;
    const messages = markAssistantCallsRunning(
        pendingAssistantCalls(state.messages).reduce(
            (current, call) => decideAssistantCall(current, call.id, 'reject'),
            state.messages,
        ),
    );
    set({ messages: [...messages, { role: 'user', text: message }] });
    void run({ conversation: state.conversationId, message, ...(context === null ? {} : { context }) });
}

export function decideAssistant(id: string, decision: AssistantDecision) {
    if (state.phase !== 'awaiting') return;
    submitDecisions(decideAssistantCall(state.messages, id, decision));
}

export function decideAllAssistant(decision: AssistantDecision) {
    if (state.phase !== 'awaiting') return;
    const messages = pendingAssistantCalls(state.messages)
        .filter((call) => call.needsApproval && call.decision === undefined)
        .reduce((current, call) => decideAssistantCall(current, call.id, decision), state.messages);
    submitDecisions(messages);
}

function submitDecisions(messages: AssistantMessage[]) {
    const decisions = assistantDecisions(messages);
    if (decisions === null) {
        set({ messages });
        return;
    }
    set({ messages: markAssistantCallsRunning(messages) });
    void run({ conversation: state.conversationId, decisions });
}

export function resumeAssistant() {
    if (isAssistantBusy(state) || state.conversationId === null) return;
    void run({ conversation: state.conversationId, resume: true });
}

export function retryAssistant() {
    if (isAssistantBusy(state) || lastRequest === null) return;
    const request = lastRequest;
    void run(request.conversation === null ? { ...request, conversation: state.conversationId } : request);
}

export function canRetryAssistant(): boolean {
    return lastRequest !== null;
}

export function stopAssistant() {
    controller?.abort();
}

export function startAssistantConversation() {
    controller?.abort();
    controller = null;
    lastRequest = null;
    pendingText = '';
    set({ conversationId: null, title: null, messages: [], phase: 'idle', stop: null, error: null });
    persist();
}

async function getJson<T>(url: string, signal?: AbortSignal): Promise<T> {
    const response = await fetch(url, {
        credentials: 'same-origin',
        signal,
        headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest' },
    });
    if (!response.ok) throw new Error(String(response.status));
    return (await response.json()) as T;
}

export async function openAssistantConversation(id: string) {
    if (endpoint === null) return;
    controller?.abort();
    const current = new AbortController();
    controller = current;
    lastRequest = null;
    set({ phase: 'loading', error: null, conversationId: id, messages: [], stop: null });
    try {
        const conversation = await getJson<AssistantConversation>(
            `${endpoint}/conversations/${encodeURIComponent(id)}`,
            current.signal,
        );
        if (controller !== current) return;
        set({
            title: conversation.title,
            messages: conversation.messages,
            stop: conversation.stop,
            phase: conversation.stop === 'approval' ? 'awaiting' : 'idle',
        });
        persist();
    } catch {
        if (controller !== current) return;
        set({ phase: 'idle', conversationId: null, title: null, messages: [] });
        persist();
    } finally {
        if (controller === current) controller = null;
    }
}

export async function loadAssistantHistory() {
    if (endpoint === null) return;
    try {
        const body = await getJson<{ conversations: AssistantConversationSummary[] }>(`${endpoint}/conversations`);
        set({ history: body.conversations });
    } catch {
        set({ history: state.history ?? [] });
    }
}

export async function deleteAssistantConversation(id: string) {
    if (endpoint === null) return;
    set({ history: (state.history ?? []).filter((conversation) => conversation.id !== id) });
    if (state.conversationId === id) startAssistantConversation();
    try {
        await fetch(`${endpoint}/conversations/${encodeURIComponent(id)}`, {
            method: 'DELETE',
            credentials: 'same-origin',
            headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest', ...csrfHeaders() },
        });
    } catch {
        void loadAssistantHistory();
    }
}

export function isAssistantBusy(current: AssistantState): boolean {
    return current.phase === 'sending' || current.phase === 'streaming' || current.phase === 'loading';
}
