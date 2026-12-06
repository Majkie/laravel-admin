import { describe, expect, it } from 'vitest';
import {
    currentStep,
    firstStepWithError,
    initialStep,
    neighbor,
    progress,
    reachableSteps,
    requiredErrors,
    stepsBefore,
    visibleSteps,
    withStepQuery,
    wizardSteps,
} from './wizard';
import type { Field, LayoutNode } from '../types';

const field = (name: string, extra: Partial<Field> = {}): Field => ({
    type: 'text',
    name,
    label: name,
    required: false,
    placeholder: null,
    helperText: null,
    props: {},
    ...extra,
});

const wizard: LayoutNode = {
    type: 'wizard',
    steps: [
        {
            key: 'details',
            label: 'Details',
            children: [{ type: 'field', name: 'title' }],
        },
        {
            key: 'feature',
            label: 'Feature',
            visibleWhen: { op: 'eq', field: 'featured', value: true },
            children: [{ type: 'field', name: 'reason' }],
        },
        {
            key: 'review',
            label: 'Review',
            children: [{ type: 'section', children: [{ type: 'field', name: 'notes' }] }],
        },
    ],
};

const all = wizardSteps(wizard);
const shown = new Set(['title', 'reason', 'notes']);

describe('wizardSteps', () => {
    it('collects the fields of each step at any depth', () => {
        expect(all.map((step) => step.fieldNames)).toEqual([['title'], ['reason'], ['notes']]);
    });
});

describe('visibleSteps', () => {
    it('skips a step whose condition does not hold', () => {
        expect(visibleSteps(all, { featured: false }, shown).map((step) => step.key)).toEqual(['details', 'review']);
        expect(visibleSteps(all, { featured: true }, shown).map((step) => step.key)).toEqual([
            'details',
            'feature',
            'review',
        ]);
    });

    it('skips a step whose fields are all hidden', () => {
        const without = new Set(['title', 'notes']);
        expect(visibleSteps(all, { featured: true }, without).map((step) => step.key)).toEqual(['details', 'review']);
    });
});

describe('initialStep', () => {
    const steps = visibleSteps(all, { featured: true }, shown);

    it('opens the step the URL names', () => {
        expect(initialStep(wizard, steps, '?step=review')).toBe('review');
    });

    it('uses start_on, counting from 1, and clamps it', () => {
        expect(initialStep({ ...wizard, startOn: 2 }, steps, '')).toBe('feature');
        expect(initialStep({ ...wizard, startOn: 9 }, steps, '')).toBe('review');
    });

    it('falls back to the first step for an unknown name', () => {
        expect(initialStep(wizard, steps, '?step=nope')).toBe('details');
    });

    it('reads a custom query parameter', () => {
        expect(initialStep({ ...wizard, queryParam: 'tab' }, steps, '?tab=review&step=feature')).toBe('review');
    });
});

describe('moving between steps', () => {
    const steps = visibleSteps(all, { featured: false }, shown);

    it('goes straight past a hidden step', () => {
        expect(neighbor(steps, 'details', 1)?.key).toBe('review');
        expect(neighbor(steps, 'review', -1)?.key).toBe('details');
        expect(neighbor(steps, 'review', 1)).toBeUndefined();
    });

    it('moves to the next visible step when the current one is hidden', () => {
        expect(currentStep(steps, all, 'feature')?.key).toBe('review');
    });

    it('counts progress over the visible steps', () => {
        expect(progress(steps, 'details')).toEqual({
            position: 1,
            total: 2,
            percent: 0,
        });
        expect(progress(steps, 'review')).toEqual({
            position: 2,
            total: 2,
            percent: 100,
        });
    });
});

describe('reachableSteps', () => {
    const steps = visibleSteps(all, { featured: true }, shown);

    it('stops at the first step that has not passed', () => {
        expect([...reachableSteps(steps, new Set(), false)]).toEqual(['details']);
        expect([...reachableSteps(steps, new Set(['details']), false)]).toEqual(['details', 'feature']);
    });

    it('opens every step of a skippable wizard', () => {
        expect(reachableSteps(steps, new Set(), true).size).toBe(3);
    });

    it('counts the steps before a deep link as done', () => {
        expect([...stepsBefore(steps, 'review')]).toEqual(['details', 'feature']);
    });
});

describe('errors', () => {
    const steps = visibleSteps(all, { featured: true }, shown);

    it('finds the first step with an error, nested paths included', () => {
        expect(firstStepWithError(steps, { notes: 'Bad' })?.key).toBe('review');
        expect(firstStepWithError(steps, { notes: 'Bad', reason: 'Bad' })?.key).toBe('feature');
        expect(firstStepWithError(steps, {})).toBeUndefined();
    });

    it('checks required fields of the step without the server', () => {
        const fields = [
            field('title', { required: true }),
            field('reason', {
                requiredWhen: { op: 'eq', field: 'featured', value: true },
            }),
        ];
        expect(requiredErrors(fields, ['title'], { title: '' })).toEqual({
            title: 'The title field is required.',
        });
        expect(requiredErrors(fields, ['reason'], { featured: false, reason: '' })).toEqual({});
        expect(requiredErrors(fields, ['reason'], { featured: true, reason: '' })).toHaveProperty('reason');
    });
});

describe('withStepQuery', () => {
    it('sets the step and keeps the other parameters', () => {
        expect(withStepQuery('?a=1&step=details', 'step', 'review')).toBe('?a=1&step=review');
        expect(withStepQuery('', 'step', 'review')).toBe('?step=review');
    });
});
