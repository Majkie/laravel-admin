import { t } from '../i18n';

export type AssistantEffect = 'read' | 'write' | 'destructive';
export type AssistantCallStatus = 'pending' | 'running' | 'done' | 'error' | 'declined';
export type AssistantStop = 'end' | 'tools' | 'approval' | 'limit' | 'max_tokens' | 'refusal';
export type AssistantDecision = 'approve' | 'reject';

export interface AssistantModel {
    id: string;
    label: string;
    description?: string | null;
}

export interface AssistantShared {
    url: string;
    name: string;
    model: string;
    models: AssistantModel[];
    suggestions: string[];
    readOnly: boolean;
}

export interface AssistantRecordsView {
    kind: 'records';
    url: string;
    title?: string | null;
}

export interface AssistantEdit {
    name: string;
    label: string;
    value: unknown;
    display: string;
}

export interface AssistantEditsView {
    kind: 'edits';
    resource: string;
    resourceLabel: string;
    key: string | null;
    title: string | null;
    url: string;
    note: string | null;
    changes: AssistantEdit[];
}

export interface AssistantWidgetView {
    kind: 'widget';
    url: string;
    title?: string | null;
}

export type AssistantView = AssistantRecordsView | AssistantEditsView | AssistantWidgetView;

export interface AssistantCall {
    id: string;
    name: string;
    input: Record<string, unknown>;
    subject: string | null;
    effect: AssistantEffect;
    needsApproval: boolean;
    status: AssistantCallStatus;
    summary?: string | null;
    preview?: string | null;
    view?: AssistantView | null;
    decision?: AssistantDecision;
}

export interface AssistantUserMessage {
    role: 'user';
    text: string;
}

export interface AssistantReply {
    role: 'assistant';
    text: string;
    calls: AssistantCall[];
    streaming?: boolean;
    stopped?: boolean;
}

export type AssistantMessage = AssistantUserMessage | AssistantReply;

export interface AssistantConversation {
    id: string;
    title: string;
    messages: AssistantMessage[];
    stop: AssistantStop | null;
}

export interface AssistantConversationSummary {
    id: string;
    title: string;
    updatedAt: string;
}

export type AssistantEvent =
    | { type: 'start'; conversation: { id: string; title: string } }
    | { type: 'text'; delta: string }
    | {
          type: 'call';
          id: string;
          name: string;
          input: Record<string, unknown>;
          subject: string | null;
          effect: AssistantEffect;
          needsApproval: boolean;
      }
    | {
          type: 'tool';
          id: string;
          status: 'done' | 'error' | 'declined';
          summary?: string | null;
          preview?: string | null;
          view?: AssistantView | null;
          wrote?: boolean;
      }
    | { type: 'done'; stop: AssistantStop }
    | { type: 'error'; message: string; code?: string };

export interface AssistantContext {
    url: string;
    title?: string;
    resource?: string;
    resourceLabel?: string;
    recordKey?: string;
    recordTitle?: string;
    search?: string;
    filters?: Record<string, string>;
    selected?: string[];
    form?: AssistantFormContext;
}

export interface AssistantFormContext {
    values: Record<string, unknown>;
    dirty: string[];
}

export interface AssistantRecordsFilter {
    name: string;
    label: string;
    value: string;
    display: string;
}

export interface AssistantRecords {
    title: string;
    indexUrl: string | null;
    columns: { name: string; label: string; sortable?: boolean }[];
    rows: { key: string; url: string | null; values: Record<string, unknown> }[];
    sort?: { column: string; direction: 'asc' | 'desc' } | null;
    searchable?: boolean;
    search?: string | null;
    filters?: AssistantRecordsFilter[];
    pagination: {
        mode: 'offset' | 'cursor';
        page?: number | null;
        lastPage?: number | null;
        total?: number | null;
        hasMore?: boolean;
        nextCursor?: string | null;
        previousCursor?: string | null;
    };
}

export interface AssistantRecordsQuery {
    page?: number;
    cursor?: string;
    sort?: { column: string; direction: 'asc' | 'desc' } | null;
    search?: string;
    dropped?: readonly string[];
}

export function assistantRecordsUrl(url: string, query: AssistantRecordsQuery): string {
    const target = new URL(url, 'http://admin.local');
    const params = target.searchParams;
    if (query.sort !== undefined) {
        if (query.sort === null) params.delete('sort');
        else params.set('sort', query.sort.direction === 'desc' ? `-${query.sort.column}` : query.sort.column);
    }
    if (query.search !== undefined) {
        if (query.search.trim() === '') params.delete('search');
        else params.set('search', query.search.trim());
    }
    for (const name of query.dropped ?? []) params.delete(`filters[${name}]`);
    if (query.page !== undefined) params.set('page', String(query.page));
    if (query.cursor !== undefined) params.set('cursor', query.cursor);
    return target.pathname + target.search;
}

export function nextAssistantSort(
    current: { column: string; direction: 'asc' | 'desc' } | null | undefined,
    column: string,
): { column: string; direction: 'asc' | 'desc' } | null {
    if (current?.column !== column) return { column, direction: 'asc' };
    return current.direction === 'asc' ? { column, direction: 'desc' } : null;
}

const EVENT_TYPES = new Set(['start', 'text', 'call', 'tool', 'done', 'error']);

export function createAssistantEventParser(onEvent: (event: AssistantEvent) => void) {
    let buffer = '';
    let name = '';
    let data: string[] = [];

    function dispatch() {
        const type = name;
        const payload = data.join('\n');
        name = '';
        data = [];
        if (!EVENT_TYPES.has(type) || payload === '') return;
        try {
            const parsed: unknown = JSON.parse(payload);
            if (parsed !== null && typeof parsed === 'object') onEvent({ ...parsed, type } as AssistantEvent);
        } catch {
            return;
        }
    }

    function line(text: string) {
        if (text === '') {
            dispatch();
            return;
        }
        if (text.startsWith(':')) return;
        const colon = text.indexOf(':');
        const field = colon === -1 ? text : text.slice(0, colon);
        const value = colon === -1 ? '' : text.slice(colon + 1).replace(/^ /, '');
        if (field === 'event') name = value;
        else if (field === 'data') data.push(value);
    }

    return {
        push(chunk: string) {
            buffer += chunk;
            let start = 0;
            for (;;) {
                const end = buffer.indexOf('\n', start);
                if (end === -1) break;
                line(buffer.slice(start, end).replace(/\r$/, ''));
                start = end + 1;
            }
            buffer = buffer.slice(start);
        },
    };
}

function lastReply(messages: AssistantMessage[]): AssistantReply | null {
    const last = messages[messages.length - 1];
    return last?.role === 'assistant' ? last : null;
}

function withReply(
    messages: AssistantMessage[],
    change: (reply: AssistantReply) => AssistantReply,
): AssistantMessage[] {
    const reply = lastReply(messages);
    if (reply?.streaming) return [...messages.slice(0, -1), change(reply)];
    return [...messages, change({ role: 'assistant', text: '', calls: [], streaming: true })];
}

function withCall(
    messages: AssistantMessage[],
    id: string,
    change: (call: AssistantCall) => AssistantCall,
): AssistantMessage[] {
    for (let index = messages.length - 1; index >= 0; index -= 1) {
        const message = messages[index];
        if (message.role !== 'assistant' || !message.calls.some((call) => call.id === id)) continue;
        const next = messages.slice();
        next[index] = { ...message, calls: message.calls.map((call) => (call.id === id ? change(call) : call)) };
        return next;
    }
    return messages;
}

export function applyAssistantEvent(messages: AssistantMessage[], event: AssistantEvent): AssistantMessage[] {
    switch (event.type) {
        case 'text':
            return event.delta === ''
                ? messages
                : withReply(messages, (reply) => ({ ...reply, text: reply.text + event.delta }));
        case 'call':
            return withReply(messages, (reply) => ({
                ...reply,
                calls: [
                    ...reply.calls,
                    {
                        id: event.id,
                        name: event.name,
                        input: event.input,
                        subject: event.subject,
                        effect: event.effect,
                        needsApproval: event.needsApproval,
                        status: 'pending',
                    },
                ],
            }));
        case 'tool':
            return withCall(messages, event.id, (call) => ({
                ...call,
                status: event.status,
                summary: event.summary ?? null,
                preview: event.preview ?? null,
                view: event.view ?? null,
            }));
        case 'done':
            return settleAssistantReply(messages, false);
        default:
            return messages;
    }
}

export function settleAssistantReply(messages: AssistantMessage[], stopped: boolean): AssistantMessage[] {
    const reply = lastReply(messages);
    if (!reply?.streaming) return messages;
    const settled: AssistantReply = { role: 'assistant', text: reply.text, calls: reply.calls };
    if (stopped) settled.stopped = true;
    if (stopped && settled.text === '' && settled.calls.length === 0) return messages.slice(0, -1);
    return [...messages.slice(0, -1), settled];
}

export function pendingAssistantCalls(messages: AssistantMessage[]): AssistantCall[] {
    const reply = lastReply(messages);
    return reply ? reply.calls.filter((call) => call.status === 'pending') : [];
}

export function decideAssistantCall(
    messages: AssistantMessage[],
    id: string,
    decision: AssistantDecision,
): AssistantMessage[] {
    return withCall(messages, id, (call) => ({ ...call, decision }));
}

export function assistantDecisions(messages: AssistantMessage[]): Record<string, AssistantDecision> | null {
    const awaiting = pendingAssistantCalls(messages).filter((call) => call.needsApproval);
    if (awaiting.length === 0 || awaiting.some((call) => call.decision === undefined)) return null;
    return Object.fromEntries(awaiting.map((call) => [call.id, call.decision as AssistantDecision]));
}

export function markAssistantCallsRunning(messages: AssistantMessage[]): AssistantMessage[] {
    const reply = lastReply(messages);
    if (!reply || !reply.calls.some((call) => call.status === 'pending')) return messages;
    const calls = reply.calls.map((call): AssistantCall => {
        if (call.status !== 'pending') return call;
        return { ...call, status: call.decision === 'reject' ? 'declined' : 'running' };
    });
    return [...messages.slice(0, -1), { ...reply, calls }];
}

function text(value: unknown): string | undefined {
    if (typeof value === 'string' && value !== '') return value;
    if (typeof value === 'number') return String(value);
    return undefined;
}

function field(source: unknown, name: string): unknown {
    return source !== null && typeof source === 'object' ? (source as Record<string, unknown>)[name] : undefined;
}

function recordKeyFromUrl(path: string, indexUrl: string | undefined): string | undefined {
    if (!indexUrl || !path.startsWith(`${indexUrl}/`)) return undefined;
    const segment = path.slice(indexUrl.length + 1).split('/')[0];
    return segment === '' || segment === 'create' ? undefined : decodeURIComponent(segment);
}

export function assistantContext(
    url: string,
    props: Record<string, unknown>,
    selected: readonly string[] = [],
): AssistantContext {
    const path = url.split(/[?#]/)[0];
    const context: AssistantContext = { url };
    const title = text(props.title);
    if (title) context.title = title;

    const resource = props.resource;
    const slug = text(field(resource, 'slug'));
    if (slug) {
        context.resource = slug;
        const label = text(field(resource, 'pluralLabel'));
        if (label) context.resourceLabel = label;
        const key = text(field(props.record, 'key')) ?? recordKeyFromUrl(path, text(field(resource, 'indexUrl')));
        if (key) {
            context.recordKey = key;
            const recordTitle = text(field(props.record, 'title'));
            if (recordTitle) context.recordTitle = recordTitle;
        }
    }

    const table = props.table;
    const search = text(field(table, 'search'));
    if (search) context.search = search;
    const filters = field(table, 'filters');
    if (Array.isArray(filters)) {
        const active: Record<string, string> = {};
        for (const filter of filters) {
            const name = text(field(filter, 'name'));
            const value = text(field(filter, 'value'));
            if (name && value) active[name] = value;
        }
        if (Object.keys(active).length > 0) context.filters = active;
    }
    if (selected.length > 0) context.selected = selected.slice(0, 100);
    return context;
}

export function assistantContextLabel(context: AssistantContext): string {
    const place = context.resourceLabel ?? context.title ?? context.url;
    if (context.recordKey) return `${place} · ${context.recordTitle ?? `#${context.recordKey}`}`;
    if (context.selected && context.selected.length > 0) {
        return `${place} · ${t('ai.context_selected', { count: context.selected.length })}`;
    }
    return place;
}

function inputText(call: AssistantCall, name: string): string | undefined {
    return text(call.input[name]);
}

function humanize(name: string): string {
    const spaced = name.replace(/[_-]+/g, ' ').trim();
    return spaced === '' ? name : spaced.charAt(0).toUpperCase() + spaced.slice(1);
}

export function assistantCallLabel(call: AssistantCall): string {
    const subject = call.subject ?? inputText(call, 'resource') ?? '';
    const key = inputText(call, 'key');
    const action = humanize(inputText(call, 'action') ?? '');
    const relation = humanize(inputText(call, 'relation') ?? '');
    switch (call.name) {
        case 'list_resources':
            return t('ai.tool.list_resources');
        case 'describe_resource':
            return t('ai.tool.describe_resource', { subject });
        case 'list_records':
            return t('ai.tool.list_records', { subject });
        case 'show_records':
            return t('ai.tool.show_records', { subject });
        case 'suggest_edits':
            return t('ai.tool.suggest_edits', { subject });
        case 'show_widget':
            return inputText(call, 'widget') === undefined
                ? t('ai.tool.list_widgets')
                : t('ai.tool.show_widget', {
                      widget: inputText(call, 'title') ?? humanize(inputText(call, 'widget') ?? ''),
                  });
        case 'get_record':
            return t('ai.tool.get_record', { subject, key });
        case 'create_record':
            return t('ai.tool.create_record', { subject });
        case 'update_record':
            return t('ai.tool.update_record', { subject, key });
        case 'delete_record':
            return t('ai.tool.delete_record', { subject, key });
        case 'run_action':
            return key === undefined
                ? t('ai.tool.run_header_action', { subject, action })
                : t('ai.tool.run_action', { subject, action, key });
        case 'run_bulk_action': {
            const keys = call.input.keys;
            return Array.isArray(keys)
                ? t('ai.tool.run_bulk_action', { subject, action, count: keys.length })
                : t('ai.tool.run_matching_action', { subject, action });
        }
        case 'attach_records':
            return t('ai.tool.attach_records', { subject, relation, key });
        case 'detach_records':
            return t('ai.tool.detach_records', { subject, relation, key });
        default:
            return humanize(call.name);
    }
}

export interface AssistantCallDetail {
    label: string;
    value: string;
}

function display(value: unknown): string {
    if (value === null || value === undefined) return '—';
    if (typeof value === 'string') return value;
    if (typeof value === 'number' || typeof value === 'boolean') return String(value);
    if (Array.isArray(value)) return value.map(display).join(', ');
    return JSON.stringify(value);
}

export function assistantCallDetails(call: AssistantCall): AssistantCallDetail[] {
    const details: AssistantCallDetail[] = [];
    const data = call.input.data;
    if (data !== null && typeof data === 'object' && !Array.isArray(data)) {
        for (const [name, value] of Object.entries(data))
            details.push({ label: humanize(name), value: display(value) });
    }
    for (const name of ['ids', 'keys']) {
        const list = call.input[name];
        if (Array.isArray(list) && list.length > 0) details.push({ label: humanize(name), value: display(list) });
    }
    const matching = call.input.matching;
    if (matching !== null && typeof matching === 'object') {
        details.push({ label: t('ai.matching'), value: display(matching) });
    }
    if (details.length === 0 && !['resource', 'key', 'action'].some((name) => name in call.input)) {
        for (const [name, value] of Object.entries(call.input))
            details.push({ label: humanize(name), value: display(value) });
    }
    return details;
}

export function assistantCellText(value: unknown): string {
    if (value === null || value === undefined || value === '') return '—';
    if (typeof value === 'boolean') return value ? t('common.yes') : t('common.no');
    return display(value);
}

export function pickAssistantModel(ai: AssistantShared, chosen: string | null): AssistantModel | null {
    const models = ai.models ?? [];
    return (
        models.find((model) => model.id === chosen) ??
        models.find((model) => model.id === ai.model) ??
        models[0] ??
        null
    );
}

export function clampAssistantWidth(width: number, viewport: number): number {
    const max = Math.max(320, Math.min(720, viewport - 480));
    return Math.round(Math.min(Math.max(width, 320), max));
}

let sharedSelection: readonly string[] = [];

export function shareAssistantSelection(keys: readonly string[]) {
    sharedSelection = keys;
}

export function sharedAssistantSelection(): readonly string[] {
    return sharedSelection;
}
