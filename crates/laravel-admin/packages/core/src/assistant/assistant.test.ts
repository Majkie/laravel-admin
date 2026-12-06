import { describe, expect, it } from 'vitest';
import {
    applyAssistantEvent,
    assistantCallDetails,
    assistantCallLabel,
    assistantContext,
    assistantContextLabel,
    assistantDecisions,
    clampAssistantWidth,
    createAssistantEventParser,
    decideAssistantCall,
    markAssistantCallsRunning,
    pendingAssistantCalls,
    pickAssistantModel,
    settleAssistantReply,
} from './assistant';
import type { AssistantCall, AssistantEvent, AssistantMessage, AssistantShared } from './assistant';

function call(id: string, overrides: Partial<AssistantCall> = {}): AssistantEvent {
    return {
        type: 'call',
        id,
        name: 'update_record',
        input: { resource: 'posts', key: '7', data: { title: 'Hello' } },
        subject: 'Posts',
        effect: 'write',
        needsApproval: true,
        ...overrides,
    } as AssistantEvent;
}

function replay(events: AssistantEvent[], from: AssistantMessage[] = []): AssistantMessage[] {
    return events.reduce(applyAssistantEvent, from);
}

describe('createAssistantEventParser', () => {
    it('assembles events across chunk boundaries and skips what it does not know', () => {
        const events: AssistantEvent[] = [];
        const parser = createAssistantEventParser((event) => events.push(event));

        parser.push('event: text\r\ndata: {"del');
        parser.push('ta":"Hi"}\r\n\r\n: keep-alive\n\nevent: update\ndata: </stream>\n\n');
        parser.push('event: done\ndata: {"stop":"end"}\n\nevent: text\ndata: not json\n\n');

        expect(events).toEqual([
            { type: 'text', delta: 'Hi' },
            { type: 'done', stop: 'end' },
        ]);
    });
});

describe('applyAssistantEvent', () => {
    it('builds one streaming reply from text and calls, then settles it', () => {
        const user: AssistantMessage = { role: 'user', text: 'Rename it' };
        const streaming = replay([{ type: 'text', delta: 'On ' }, { type: 'text', delta: 'it.' }, call('a')], [user]);

        expect(streaming).toHaveLength(2);
        expect(streaming[1]).toMatchObject({
            text: 'On it.',
            streaming: true,
            calls: [{ id: 'a', status: 'pending' }],
        });

        const settled = applyAssistantEvent(streaming, { type: 'done', stop: 'approval' });
        expect(settled[1]).toEqual({
            role: 'assistant',
            text: 'On it.',
            calls: streaming[1].role === 'assistant' ? streaming[1].calls : [],
        });
    });

    it('attaches a tool result to the call of an earlier reply', () => {
        const first = replay([call('a'), { type: 'done', stop: 'tools' }]);
        const next = replay(
            [
                { type: 'tool', id: 'a', status: 'done', summary: 'Updated', wrote: true },
                { type: 'text', delta: 'Done.' },
            ],
            first,
        );

        expect(next).toHaveLength(2);
        expect(next[0]).toMatchObject({ calls: [{ id: 'a', status: 'done', summary: 'Updated' }] });
        expect(next[1]).toMatchObject({ text: 'Done.', streaming: true });
    });

    it('drops an empty reply that was stopped and marks a partial one', () => {
        const empty = replay([{ type: 'text', delta: '' }]);
        expect(settleAssistantReply(empty, true)).toEqual([]);

        const partial = settleAssistantReply(replay([{ type: 'text', delta: 'Half' }]), true);
        expect(partial).toEqual([{ role: 'assistant', text: 'Half', calls: [], stopped: true }]);
    });
});

describe('approvals', () => {
    it('yields decisions only once every call that needs one has it', () => {
        let messages = replay([
            call('a'),
            call('b', { effect: 'destructive' }),
            call('c', { name: 'list_records', effect: 'read', needsApproval: false }),
            { type: 'done', stop: 'approval' },
        ]);
        expect(pendingAssistantCalls(messages)).toHaveLength(3);
        expect(assistantDecisions(messages)).toBeNull();

        messages = decideAssistantCall(messages, 'a', 'approve');
        expect(assistantDecisions(messages)).toBeNull();

        messages = decideAssistantCall(messages, 'b', 'reject');
        expect(assistantDecisions(messages)).toEqual({ a: 'approve', b: 'reject' });

        const running = markAssistantCallsRunning(messages);
        expect(running[0]).toMatchObject({
            calls: [{ status: 'running' }, { status: 'declined' }, { status: 'running' }],
        });
    });
});

describe('assistantContext', () => {
    it('describes a record page from its props', () => {
        const context = assistantContext('/admin/posts/7/edit?tab=seo', {
            title: 'Edit post',
            resource: { slug: 'posts', pluralLabel: 'Posts', indexUrl: '/admin/posts' },
            record: { key: 7, title: 'Hello world' },
        });

        expect(context).toEqual({
            url: '/admin/posts/7/edit?tab=seo',
            title: 'Edit post',
            resource: 'posts',
            resourceLabel: 'Posts',
            recordKey: '7',
            recordTitle: 'Hello world',
        });
        expect(assistantContextLabel(context)).toBe('Posts · Hello world');
    });

    it('carries the search, the active filters and the selection of a table', () => {
        const context = assistantContext(
            '/admin/posts',
            {
                resource: { slug: 'posts', pluralLabel: 'Posts', indexUrl: '/admin/posts' },
                table: {
                    search: 'draft',
                    filters: [
                        { name: 'status', value: 'draft' },
                        { name: 'author', value: null },
                    ],
                },
            },
            ['1', '2'],
        );

        expect(context).toMatchObject({ search: 'draft', filters: { status: 'draft' }, selected: ['1', '2'] });
        expect(context.recordKey).toBeUndefined();
    });

    it('reads the record key from the URL and ignores the create page', () => {
        const resource = { slug: 'posts', indexUrl: '/admin/posts' };
        expect(assistantContext('/admin/posts/a%20b', { resource }).recordKey).toBe('a b');
        expect(assistantContext('/admin/posts/create', { resource }).recordKey).toBeUndefined();
    });
});

describe('call presentation', () => {
    const base: AssistantCall = {
        id: 'a',
        name: 'update_record',
        input: { resource: 'posts', key: '7', data: { title: 'Hello', is_featured: true, tags: ['a', 'b'] } },
        subject: 'Posts',
        effect: 'write',
        needsApproval: true,
        status: 'pending',
    };

    it('lists the fields a write would set', () => {
        expect(assistantCallDetails(base)).toEqual([
            { label: 'Title', value: 'Hello' },
            { label: 'Is featured', value: 'true' },
            { label: 'Tags', value: 'a, b' },
        ]);
    });

    it('shows nothing extra for a call its label already describes', () => {
        expect(assistantCallDetails({ ...base, name: 'get_record', input: { resource: 'posts', key: '7' } })).toEqual(
            [],
        );
    });

    it('falls back to a readable name for a tool it does not know', () => {
        expect(assistantCallLabel({ ...base, name: 'refund_order', input: {} })).toBe('Refund order');
    });
});

describe('clampAssistantWidth', () => {
    it('keeps the panel between its minimum and what the viewport leaves', () => {
        expect(clampAssistantWidth(100, 1600)).toBe(320);
        expect(clampAssistantWidth(900, 1600)).toBe(720);
        expect(clampAssistantWidth(600, 1000)).toBe(520);
        expect(clampAssistantWidth(600, 700)).toBe(320);
    });
});

describe('pickAssistantModel', () => {
    const ai: AssistantShared = {
        url: '/admin/-/ai',
        name: 'Assistant',
        model: 'opus',
        models: [
            { id: 'haiku', label: 'Fast' },
            { id: 'opus', label: 'Thorough' },
        ],
        suggestions: [],
        readOnly: false,
    };

    it('uses the chosen model when the panel still offers it', () => {
        expect(pickAssistantModel(ai, 'haiku')?.label).toBe('Fast');
    });

    it('falls back to the default for a missing or stale choice', () => {
        expect(pickAssistantModel(ai, null)?.id).toBe('opus');
        expect(pickAssistantModel(ai, 'retired')?.id).toBe('opus');
    });

    it('returns nothing when no models are offered', () => {
        expect(pickAssistantModel({ ...ai, models: [] }, 'haiku')).toBeNull();
    });
});
