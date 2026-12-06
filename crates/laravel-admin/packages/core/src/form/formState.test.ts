import { describe, expect, it } from 'vitest';
import { dependencyState, liveDelay, patchField, patchedValue } from './formState';
import { optionsIdsUrl, optionsSearchUrl } from './options';
import type { Field } from '../types';

const field = (overrides: Partial<Field> = {}): Field => ({
    type: 'select',
    name: 'city_id',
    label: 'City',
    required: false,
    placeholder: null,
    helperText: null,
    props: { options: [{ value: 1, label: 'Amsterdam' }] },
    ...overrides,
});

describe('patchField', () => {
    it('replaces options and visibility, and nothing else', () => {
        const patched = patchField(field({ helperText: 'Pick one' }), {
            options: [{ value: 2, label: 'Brussels' }],
            hidden: true,
        });
        expect(patched.props.options).toEqual([{ value: 2, label: 'Brussels' }]);
        expect(patched.hidden).toBe(true);
        expect(patched.disabled).toBeUndefined();
        expect(patched.helperText).toBe('Pick one');
    });

    it('returns the same field for no patch', () => {
        const original = field();
        expect(patchField(original, undefined)).toBe(original);
        expect(patchField(original, {}).props).toBe(original.props);
    });
});

describe('liveDelay', () => {
    it('waits for a pause in typing, but not for a choice', () => {
        expect(liveDelay(field({ type: 'text' }), 'abc')).toBe(300);
        expect(liveDelay(field(), 3)).toBe(0);
        expect(liveDelay(field({ live: { on: 'change', debounce: 800, validate: true } }), 'abc')).toBe(800);
    });
});

describe('patchedValue', () => {
    it('never leaves a text input holding null', () => {
        expect(patchedValue(field({ type: 'text' }), null)).toBe('');
        expect(patchedValue(field({ type: 'select' }), null)).toBeNull();
        expect(patchedValue(field({ type: 'multiselect' }), null)).toEqual([]);
        expect(patchedValue(field({ type: 'text' }), 'slug')).toBe('slug');
    });
});

describe('dependencyState', () => {
    it('picks the fields a scope depends on', () => {
        const dependent = field({ props: { dependsOn: ['country_id'] } });
        expect(dependencyState(dependent, { country_id: 3, title: 'x' })).toEqual({ country_id: 3 });
        expect(dependencyState(dependent, {})).toEqual({ country_id: null });
        expect(dependencyState(field(), { country_id: 3 })).toBeNull();
    });
});

describe('options urls', () => {
    it('carries the search term and the dependency state', () => {
        const url = optionsSearchUrl('/admin/posts/options/city_id', ' ams ', { country_id: 3 });
        const params = new URL(url, 'http://localhost').searchParams;
        expect(params.get('search')).toBe('ams');
        expect(JSON.parse(params.get('state') ?? '{}')).toEqual({ country_id: 3 });
        expect(optionsSearchUrl('/options/x', '')).toBe('/options/x');
    });

    it('looks keys up by id, repeating the parameter', () => {
        expect(optionsIdsUrl('/options/x?search=a', [1, 'b'])).toBe('/options/x?ids=1&ids=b');
    });
});
