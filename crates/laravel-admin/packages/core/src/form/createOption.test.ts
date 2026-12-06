import { afterEach, describe, expect, it, vi } from 'vitest';
import { CreateOptionError, createOptionOf, firstMessages, postCreateOption } from './createOption';
import type { Field } from '../types';

const field = (props: Record<string, unknown>): Field => ({
    type: 'select',
    name: 'author_id',
    label: 'Author',
    required: false,
    placeholder: null,
    helperText: null,
    props,
});

afterEach(() => vi.unstubAllGlobals());

describe('createOptionOf', () => {
    it('reads the dialog the server sent', () => {
        const config = {
            url: '/admin/posts/create-option/author_id',
            label: 'Create author',
            form: { fields: [] },
        };
        expect(createOptionOf(field({ createOption: config }))).toEqual(config);
    });

    it('is null for a field without one', () => {
        expect(createOptionOf(field({}))).toBeNull();
        expect(createOptionOf(field({ createOption: { label: 'x' } }))).toBeNull();
    });
});

describe('firstMessages', () => {
    it('keeps the first message of each field', () => {
        expect(
            firstMessages({
                name: ['Required.', 'Too short.'],
                email: 'Invalid.',
                odd: 3,
            }),
        ).toEqual({
            name: 'Required.',
            email: 'Invalid.',
        });
        expect(firstMessages(null)).toEqual({});
    });
});

describe('postCreateOption', () => {
    const answer = (status: number, body: unknown) =>
        vi.stubGlobal(
            'fetch',
            vi.fn().mockResolvedValue({
                status,
                ok: status < 400,
                json: async () => body,
            }),
        );

    it('resolves with the created option', async () => {
        answer(200, { option: { value: 7, label: 'Ann' } });
        await expect(postCreateOption('/x', { name: 'Ann' })).resolves.toEqual({
            value: 7,
            label: 'Ann',
        });
    });

    it('rejects with the field errors of a 422', async () => {
        answer(422, { message: 'Invalid', errors: { name: ['Required.'] } });
        const error = await postCreateOption('/x', {}).catch((caught: unknown) => caught);
        expect(error).toBeInstanceOf(CreateOptionError);
        expect((error as CreateOptionError).errors).toEqual({ name: 'Required.' });
    });

    it('rejects a forbidden request', async () => {
        answer(403, {});
        await expect(postCreateOption('/x', {})).rejects.toThrow('not allowed');
    });
});
