import { describe, expect, it } from 'vitest';
import {
    errorsWithin,
    fieldError,
    gridColumns,
    hasContainers,
    layoutNodes,
    nodeFieldNames,
    onlyContainers,
    spanOf,
} from './layout';
import type { Field, FormSchema, LayoutNode } from '../types';

const field = (name: string): Field => ({
    type: 'text',
    name,
    label: name,
    required: false,
    placeholder: null,
    helperText: null,
    props: {},
});

describe('layoutNodes', () => {
    it('lists the fields in order when the form has no layout', () => {
        const schema: FormSchema = { fields: [field('a'), field('b')] };
        expect(layoutNodes(schema).map((node) => node.name)).toEqual(['a', 'b']);
    });

    it('keeps the layout and appends the fields it does not place', () => {
        const schema: FormSchema = {
            fields: [field('a'), field('b'), field('c')],
            layout: [
                { type: 'section', heading: 'S', children: [{ type: 'field', name: 'a' }] },
                { type: 'field', name: 'b' },
            ],
        };
        const nodes = layoutNodes(schema);
        expect(nodes.map((node) => node.name ?? node.heading)).toEqual(['S', 'b', 'c']);
        expect(hasContainers(nodes)).toBe(true);
        expect(onlyContainers(nodes)).toBe(false);
    });

    it('places the fields inside tabs too', () => {
        const tabs: LayoutNode = {
            type: 'tabs',
            tabs: [
                { label: 'One', children: [{ type: 'field', name: 'a' }] },
                { label: 'Two', children: [{ type: 'section', children: [{ type: 'field', name: 'b' }] }] },
            ],
        };
        expect(nodeFieldNames(tabs)).toEqual(['a', 'b']);
        expect(layoutNodes({ fields: [field('a'), field('b')], layout: [tabs] })).toHaveLength(1);
    });
});

describe('spanOf and gridColumns', () => {
    it('clamps a span to the grid', () => {
        expect(spanOf(undefined, 3)).toBe(1);
        expect(spanOf('full', 3)).toBe(3);
        expect(spanOf(5, 2)).toBe(2);
        expect(spanOf(0, 2)).toBe(1);
    });

    it('keeps a grid between one and six columns', () => {
        expect(gridColumns(undefined)).toBe(1);
        expect(gridColumns(9)).toBe(6);
        expect(gridColumns(2)).toBe(2);
    });
});

describe('errors by path', () => {
    const errors = { title: 'Required', 'tags.2': 'Too long', 'items.0.name': 'Required', 'items.1.name': 'Bad' };

    it('finds the error of a field or of its items', () => {
        expect(fieldError(errors, 'title')).toBe('Required');
        expect(fieldError(errors, 'tags')).toBe('Too long');
        expect(fieldError(errors, 'items')).toBe('Required');
        expect(fieldError(errors, 'body')).toBeUndefined();
    });

    it('strips the prefix for the fields of a repeater', () => {
        expect(errorsWithin(errors, 'items')).toEqual({ '0.name': 'Required', '1.name': 'Bad' });
    });
});
