import { describe, expect, it } from 'vitest';
import type { AssistantEditsView } from './assistant';
import { assistantFormContext, pickBaseline, suggestedChanges, suggestedValue, suggestsFor } from './suggestions';
import type { Field } from '../types';

const field = (overrides: Partial<Field> = {}): Field => ({
    type: 'text',
    name: 'title',
    label: 'Title',
    required: false,
    placeholder: null,
    helperText: null,
    props: {},
    ...overrides,
});

const status = field({
    type: 'select',
    name: 'status',
    label: 'Status',
    props: {
        options: [
            { value: 1, label: 'Draft' },
            { value: 2, label: 'Published' },
        ],
    },
});

const view = (changes: AssistantEditsView['changes']): AssistantEditsView => ({
    kind: 'edits',
    resource: 'posts',
    resourceLabel: 'Post',
    key: '4',
    title: 'Hello',
    url: '/admin/posts/4/edit',
    note: null,
    changes,
});

describe('assistantFormContext', () => {
    const fields = [
        field(),
        field({ name: 'password', props: { secret: true } }),
        field({ name: 'cover', type: 'image-upload' }),
        field({ name: 'token', type: 'hidden' }),
    ];

    it('shares the values the user sees and names the edited ones', () => {
        const context = assistantFormContext(
            fields,
            { title: 'New', password: 'secret', cover: 'a.png', token: 'x' },
            { title: 'Old', password: '', cover: 'a.png', token: 'x' },
        );
        expect(context).toEqual({ values: { title: 'New' }, dirty: ['title'] });
    });

    it('clips long text and is null without shareable fields', () => {
        const context = assistantFormContext([field()], { title: 'x'.repeat(3000) }, {});
        expect(String(context?.values.title)).toHaveLength(2001);
        expect(assistantFormContext([field({ type: 'hidden' })], { title: 'x' }, {})).toBeNull();
    });
});

describe('suggestsFor', () => {
    it('matches the form of the same resource and record', () => {
        const edits = view([]);
        expect(suggestsFor(edits, { resource: 'posts', key: '4' })).toBe(true);
        expect(suggestsFor(edits, { resource: 'posts', key: '5' })).toBe(false);
        expect(suggestsFor(edits, { resource: 'tags', key: '4' })).toBe(false);
        expect(suggestsFor(edits, null)).toBe(false);
        expect(suggestsFor({ ...edits, key: null }, { resource: 'posts', key: null })).toBe(true);
    });
});

describe('suggestedValue', () => {
    it('keeps the type of the option it names', () => {
        expect(suggestedValue(status, '2')).toBe(2);
        expect(suggestedValue(field({ ...status, type: 'multiselect' }), ['1', 2])).toEqual([1, 2]);
        expect(suggestedValue(field(), null)).toBe('');
    });
});

describe('suggestedChanges', () => {
    const fields = [field(), status, field({ name: 'locked', label: 'Locked', disabled: true })];
    const current = { title: 'Old title', status: 1, locked: 'a' };
    const edits = view([
        { name: 'title', label: 'Title', value: 'New title', display: 'New title' },
        { name: 'status', label: 'Status', value: '2', display: '2' },
        { name: 'locked', label: 'Locked', value: 'b', display: 'b' },
        { name: 'missing', label: 'Missing', value: 'x', display: 'x' },
    ]);

    it('describes each change against the form', () => {
        const [title, state, locked, missing] = suggestedChanges(edits, fields, current, null);
        expect(title).toMatchObject({ from: 'Old title', to: 'New title', applicable: true, unchanged: false });
        expect(state).toMatchObject({ value: 2, from: 'Draft', to: 'Published', applicable: true });
        expect(locked.applicable).toBe(false);
        expect(missing).toMatchObject({ applicable: false, to: 'x' });
    });

    it('knows what is already in the form and what the user changed since', () => {
        const baseline = pickBaseline(edits, current);
        expect(baseline).toEqual({ title: 'Old title', status: 1, locked: 'a' });
        const [title, state] = suggestedChanges(edits, fields, { ...current, title: 'Mine', status: 2 }, baseline);
        expect(title).toMatchObject({ drifted: true, unchanged: false });
        expect(state).toMatchObject({ unchanged: true });
    });

    it('uses the server label for an option it cannot resolve', () => {
        const remote = field({ type: 'select', name: 'author_id', label: 'Author', props: { options: [] } });
        const [author] = suggestedChanges(
            view([{ name: 'author_id', label: 'Author', value: 9, display: 'Ada' }]),
            [remote],
            { author_id: null },
            null,
        );
        expect(author).toMatchObject({ value: 9, to: 'Ada' });
    });
});
