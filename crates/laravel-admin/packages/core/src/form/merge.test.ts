import { describe, expect, it } from 'vitest';
import { changedFields, fieldValueText, mergeFormValues, sameValue } from './merge';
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

describe('sameValue', () => {
    it('treats empty values alike', () => {
        expect(sameValue(null, '')).toBe(true);
        expect(sameValue(undefined, null)).toBe(true);
        expect(sameValue('', 0)).toBe(false);
        expect(sameValue(false, null)).toBe(false);
    });

    it('compares scalars by their text', () => {
        expect(sameValue(3, '3')).toBe(true);
        expect(sameValue('a', 'b')).toBe(false);
    });

    it('ignores the order of scalar lists and keeps it for lists of items', () => {
        expect(sameValue([1, 2], ['2', '1'])).toBe(true);
        expect(sameValue([1, 2], [1, 3])).toBe(false);
        expect(sameValue([{ a: 1 }, { a: 2 }], [{ a: 2 }, { a: 1 }])).toBe(false);
        expect(sameValue([{ a: 1, b: null }], [{ a: '1' }])).toBe(true);
    });
});

describe('mergeFormValues', () => {
    const base = { title: 'Hello', status: 'draft', body: 'Text', tags: [1] };

    it('takes their change to a field I did not touch', () => {
        const merge = mergeFormValues(base, base, { ...base, status: 'published' });
        expect(merge.values.status).toBe('published');
        expect(merge.updated).toEqual(['status']);
        expect(merge.conflicts).toEqual([]);
    });

    it('keeps my edit when they did not touch the field', () => {
        const merge = mergeFormValues(base, { ...base, title: 'Mine' }, { ...base, status: 'published' });
        expect(merge.values).toMatchObject({ title: 'Mine', status: 'published' });
        expect(merge.conflicts).toEqual([]);
    });

    it('reports a conflict when both changed a field differently and keeps mine', () => {
        const merge = mergeFormValues(base, { ...base, title: 'Mine' }, { ...base, title: 'Theirs' });
        expect(merge.values.title).toBe('Mine');
        expect(merge.updated).toEqual([]);
        expect(merge.conflicts).toEqual([{ name: 'title', mine: 'Mine', theirs: 'Theirs' }]);
    });

    it('sees no conflict when both made the same change', () => {
        const merge = mergeFormValues(base, { ...base, tags: [1, 2] }, { ...base, tags: [2, 1] });
        expect(merge.updated).toEqual([]);
        expect(merge.conflicts).toEqual([]);
    });

    it('leaves fields the server does not send alone', () => {
        const merge = mergeFormValues(base, { ...base, extra: 'x' }, { title: 'Theirs' });
        expect(merge.values).toMatchObject({ extra: 'x', title: 'Theirs', body: 'Text' });
    });
});

describe('changedFields', () => {
    it('lists the fields that differ from the base', () => {
        expect(changedFields({ a: 1, b: '' }, { a: 2, b: null, c: 'new' })).toEqual(['a', 'c']);
    });
});

describe('fieldValueText', () => {
    it('shows option labels, also for lists', () => {
        const select = field({
            type: 'select',
            props: {
                options: [
                    { value: 1, label: 'Draft' },
                    { value: 2, label: 'Published' },
                ],
            },
        });
        expect(fieldValueText(select, 2)).toBe('Published');
        expect(fieldValueText(select, [1, '2'])).toBe('Draft, Published');
    });

    it('strips markup from rich text and clips long text', () => {
        expect(fieldValueText(field({ type: 'rich-editor' }), '<p>Hello <b>there</b></p>')).toBe('Hello there');
        expect(fieldValueText(field(), 'x'.repeat(400))).toHaveLength(160);
    });

    it('names empty values and booleans', () => {
        expect(fieldValueText(field(), '')).toBe('—');
        expect(fieldValueText(field(), [])).toBe('—');
        expect(fieldValueText(field({ type: 'toggle' }), true)).toBe('common.yes');
    });
});
