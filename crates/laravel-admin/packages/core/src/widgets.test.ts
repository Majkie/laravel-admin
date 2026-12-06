import { describe, expect, it } from 'vitest';
import {
    areaPath,
    barLayout,
    chartIsEmpty,
    chartLayout,
    pieSlices,
    stackBands,
    stackTotals,
    widgetSpans,
    widgetUrl,
    type ChartDataset,
} from './widgets';

const datasets: ChartDataset[] = [
    { label: 'A', data: [1, 2, 3] },
    { label: 'B', data: [4, 0, 1] },
];

describe('widgetSpans', () => {
    it('gives narrow widgets half a row and wide ones a full row from sm', () => {
        expect(widgetSpans({ columnSpan: 3 })).toEqual({ base: 12, sm: 6, md: 6, lg: 3 });
        expect(widgetSpans({ columnSpan: 8 })).toEqual({ base: 12, sm: 12, md: 12, lg: 8 });
    });

    it('takes explicit breakpoints and clamps them', () => {
        expect(widgetSpans({ columnSpan: 4, columnSpanSm: 12, columnSpanMd: 6 })).toEqual({
            base: 12,
            sm: 12,
            md: 6,
            lg: 4,
        });
        expect(widgetSpans({ columnSpan: 40, columnSpanMd: 0 }).lg).toBe(12);
        expect(widgetSpans({ columnSpan: null }).lg).toBe(12);
    });
});

describe('widgetUrl', () => {
    it('sets, replaces and removes query params while keeping the rest', () => {
        expect(widgetUrl('/admin?a=1&b=2', { b: '3', c: 'x y', a: null })).toBe('/admin?b=3&c=x+y');
    });

    it('keeps an empty value so a cleared filter overrides its default', () => {
        expect(widgetUrl('/admin', { 'filters[period]': '' })).toBe('/admin?filters%5Bperiod%5D=');
    });
});

describe('stacking', () => {
    it('sums datasets per label and ignores negatives', () => {
        expect(stackTotals(datasets)).toEqual([5, 2, 4]);
        expect(stackTotals([{ label: 'x', data: [-3, 2] }])).toEqual([0, 2]);
    });

    it('accumulates bands from the bottom', () => {
        expect(stackBands(datasets)).toEqual([
            { lower: [0, 0, 0], upper: [1, 2, 3] },
            { lower: [1, 2, 3], upper: [5, 2, 4] },
        ]);
    });

    it('scales the axis to the stack, not the tallest series', () => {
        const flat = chartLayout(['a', 'b', 'c'], datasets, 300, 200);
        const stacked = chartLayout(['a', 'b', 'c'], datasets, 300, 200, true);
        expect(stacked.ticks.at(-1)?.value).toBeGreaterThan(flat.ticks.at(-1)?.value ?? 0);
    });

    it('draws one bar per dataset and label, hiding the empty segment', () => {
        const layout = chartLayout(['a', 'b', 'c'], datasets, 300, 200, true);
        const bars = barLayout(layout, datasets, true);
        expect(bars).toHaveLength(6);
        expect(bars.find((bar) => bar.dataset === 1 && bar.index === 1)?.path).toBe('');
    });
});

describe('areaPath', () => {
    it('closes the upper line back along the lower one', () => {
        const path = areaPath(
            [
                [0, 1],
                [10, 2],
            ],
            [
                [0, 9],
                [10, 9],
            ],
        );
        expect(path).toBe('M0.0 1.0 L10.0 2.0 L10.0 9.0 L0.0 9.0 Z');
        expect(areaPath([], [])).toBe('');
    });
});

describe('pieSlices', () => {
    it('splits the circle by value and skips zeros', () => {
        const slices = pieSlices([1, 0, 3], 50, 50, 40);
        expect(slices.map((slice) => slice.index)).toEqual([0, 2]);
        expect(slices.map((slice) => slice.fraction)).toEqual([0.25, 0.75]);
        expect(slices[1].path).toContain('0 1 1');
    });

    it('draws a lone slice as a nearly closed ring and a doughnut with a hole', () => {
        const [only] = pieSlices([5], 50, 50, 40, 25);
        expect(only.fraction).toBe(1);
        expect(only.path.endsWith('Z')).toBe(true);
        expect(only.path).toContain('A25 25');
    });

    it('returns nothing when there is nothing to split', () => {
        expect(pieSlices([0, 0], 0, 0, 10)).toEqual([]);
        expect(pieSlices([-1, Number.NaN], 0, 0, 10)).toEqual([]);
    });
});

describe('chartIsEmpty', () => {
    it('is empty without labels or datasets, and for a pie of zeros', () => {
        expect(chartIsEmpty({ kind: 'line', labels: [], datasets })).toBe(true);
        expect(chartIsEmpty({ kind: 'line', labels: ['a'], datasets: [] })).toBe(true);
        expect(chartIsEmpty({ kind: 'pie', labels: ['a'], datasets: [{ label: 'x', data: [0] }] })).toBe(true);
        expect(chartIsEmpty({ kind: 'bar', labels: ['a'], datasets: [{ label: 'x', data: [0] }] })).toBe(false);
    });
});
