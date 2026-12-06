import { intlLocale, t } from './i18n';
import type { BadgeColor, TableData } from './types';

/** A dashboard widget as serialized by the server. `props` depend on `type`. */
export interface Widget<P = Record<string, unknown>> {
    type: string;
    name: string;
    /** Grid columns (1-12) the widget spans on large screens. */
    columnSpan: number;
    columnSpanMd?: number;
    columnSpanSm?: number;
    /** Seconds between reloads of the prop that holds the widget; absent when it does not poll. */
    poll?: number;
    props: P;
}

/** A dashboard slot: a widget that loads as its own deferred prop, or `columnSpan: null` for the batch prop. */
export interface WidgetSlot {
    prop: string;
    name: string;
    columnSpan: number | null;
    columnSpanMd?: number | null;
    columnSpanSm?: number | null;
}

export interface WidgetSpans {
    base: number;
    sm: number;
    md: number;
    lg: number;
}

const clampSpan = (span: number) => Math.min(12, Math.max(1, Math.round(span)));

/** Grid columns per breakpoint: full width on phones, half (or full for wide widgets) from `sm`, then as configured. */
export function widgetSpans(spans: {
    columnSpan: number | null;
    columnSpanMd?: number | null;
    columnSpanSm?: number | null;
}): WidgetSpans {
    const lg = clampSpan(spans.columnSpan ?? 12);
    const sm = clampSpan(spans.columnSpanSm ?? (lg >= 6 ? 12 : 6));
    const md = clampSpan(spans.columnSpanMd ?? sm);
    return { base: 12, sm, md, lg };
}

/** The URL of `href` with the query `params` set; null or undefined removes one, an empty string keeps `key=`. */
export function widgetUrl(href: string, params: Record<string, string | null | undefined>): string {
    const url = new URL(href, 'http://admin.local');
    for (const [key, value] of Object.entries(params)) {
        if (value === null || value === undefined) url.searchParams.delete(key);
        else url.searchParams.set(key, value);
    }
    return `${url.pathname}${url.search}${url.hash}`;
}

export interface WidgetFilterProps {
    param: string;
    options: { value: string; label: string }[];
    value: string;
}

export interface DashboardFilterValue {
    name: string;
    value: string | null;
}

/** The widget's props as the typed shape its component expects. */
export function widgetProps<P>(widget: Widget): P {
    return widget.props as P;
}

export type Trend = 'up' | 'down' | 'flat';

/** Color names for stats and chart datasets; `accent` follows the panel's accent color. */
export type WidgetColor = 'accent' | BadgeColor;

export interface StatProps {
    label: string;
    value: string | number;
    description?: string;
    trend?: Trend;
    color?: WidgetColor;
    series?: number[];
}

export interface ChartDataset {
    label: string;
    data: number[];
    color?: WidgetColor;
}

export interface ChartProps {
    kind: ChartKind;
    heading: string;
    description?: string;
    labels: string[];
    datasets: ChartDataset[];
    stacked?: boolean;
    height?: number;
    empty?: string;
    filter?: WidgetFilterProps;
}

export type ChartKind = 'line' | 'area' | 'bar' | 'pie' | 'doughnut';

export function isRound(kind: ChartKind): boolean {
    return kind === 'pie' || kind === 'doughnut';
}

/** Whether there is nothing to draw: no labels, no datasets, or only zeros in a pie. */
export function chartIsEmpty(props: Pick<ChartProps, 'kind' | 'labels' | 'datasets'>): boolean {
    if (props.labels.length === 0 || props.datasets.length === 0) return true;
    if (isRound(props.kind)) return !(props.datasets[0].data ?? []).some((value) => value > 0);
    return false;
}

export interface TableWidgetProps {
    heading: string;
    table: TableData;
}

/** Datasets without a color take these in order. */
const palette: WidgetColor[] = ['accent', 'yellow', 'blue', 'red', 'green'];

export function datasetColor(dataset: ChartDataset, index: number): WidgetColor {
    return dataset.color ?? palette[index % palette.length];
}

/** A stat's explicit color, else green or red for a moving trend, else the accent. */
export function statColor(props: Pick<StatProps, 'color' | 'trend'>): WidgetColor {
    if (props.color) return props.color;
    if (props.trend === 'up') return 'green';
    if (props.trend === 'down') return 'red';
    return props.trend === 'flat' ? 'gray' : 'accent';
}

export function trendLabel(trend: Trend): string {
    return {
        up: t('widgets.increasing', {}, 'Increasing'),
        down: t('widgets.decreasing', {}, 'Decreasing'),
        flat: t('widgets.unchanged', {}, 'Unchanged'),
    }[trend];
}

/** `1,280` or `3.5`: stable between server and client rendering. */
export function formatNumber(value: number): string {
    return value.toLocaleString(intlLocale(), { maximumFractionDigits: 2 });
}

/** `1.2k`, for axis ticks. */
export function formatCompact(value: number): string {
    return value.toLocaleString(intlLocale(), { notation: 'compact', maximumFractionDigits: 1 });
}

export function statValue(value: string | number): string {
    return typeof value === 'number' ? formatNumber(value) : value;
}

/** Ticks from 0 up to `max`, stepping by 1, 2 or 5 times a power of ten (whole numbers when `integer`). */
export function niceTicks(max: number, count = 4, integer = false): number[] {
    if (!Number.isFinite(max) || max <= 0) return [0, 1];
    const rough = max / count;
    const magnitude = 10 ** Math.floor(Math.log10(rough));
    const nice = ([1, 2, 5, 10].find((multiple) => multiple * magnitude >= rough) ?? 10) * magnitude;
    const step = integer ? Math.max(1, nice) : nice;
    const ticks: number[] = [];
    for (let tick = 0; tick < max + step * 0.999; tick += step) {
        ticks.push(Number(tick.toFixed(10)));
    }
    return ticks;
}

export interface ChartBox {
    width: number;
    height: number;
    left: number;
    right: number;
    top: number;
    bottom: number;
}

export interface ChartLayout {
    box: ChartBox;
    ticks: { value: number; y: number }[];
    /** Horizontal center of each label's band. */
    centers: number[];
    band: number;
    y: (value: number) => number;
}

/** Plot area, ticks and scales for a chart drawn at `width` x `height` pixels. Values start at zero. */
export function chartLayout(
    labels: string[],
    datasets: ChartDataset[],
    width: number,
    height: number,
    stacked = false,
): ChartLayout {
    const values = (stacked ? stackTotals(datasets) : datasets.flatMap((dataset) => dataset.data)).filter(
        Number.isFinite,
    );
    const ticks = niceTicks(Math.max(0, ...values), 4, values.every(Number.isInteger));
    const top = 8;
    const bottom = 26;
    const left = Math.max(...ticks.map((tick) => formatCompact(tick).length)) * 6.5 + 14;
    const box: ChartBox = { width, height, left, right: 8, top, bottom };
    const plotWidth = Math.max(1, width - box.left - box.right);
    const plotHeight = Math.max(1, height - top - bottom);
    const ceiling = ticks[ticks.length - 1];
    const y = (value: number) => top + plotHeight - (Math.max(0, value) / ceiling) * plotHeight;
    const band = plotWidth / Math.max(1, labels.length);

    return {
        box,
        ticks: ticks.map((value) => ({ value, y: y(value) })),
        centers: labels.map((_, index) => box.left + band * (index + 0.5)),
        band,
        y,
    };
}

/** The sum of every dataset at each label. */
export function stackTotals(datasets: ChartDataset[]): number[] {
    const length = Math.max(0, ...datasets.map((dataset) => dataset.data.length));
    return Array.from({ length }, (_, index) =>
        datasets.reduce((sum, dataset) => sum + Math.max(0, dataset.data[index] ?? 0), 0),
    );
}

/** For each dataset, the running total below (`lower`) and at (`upper`) every label. */
export function stackBands(datasets: ChartDataset[]): { lower: number[]; upper: number[] }[] {
    const running = stackTotals(datasets).map(() => 0);
    return datasets.map((dataset) => {
        const lower = [...running];
        const upper = running.map((total, index) => total + Math.max(0, dataset.data[index] ?? 0));
        upper.forEach((total, index) => (running[index] = total));
        return { lower, upper };
    });
}

/** The closed outline of the area between two lines of equal length, upper left to right, lower back. */
export function areaPath(upper: [number, number][], lower: [number, number][]): string {
    if (upper.length === 0) return '';
    const back = [...lower].reverse();
    return `${linePath(upper)} ${back.map(([x, y]) => `L${x.toFixed(1)} ${y.toFixed(1)}`).join(' ')} Z`;
}

/** Show every n-th x label so labels keep at least `minGap` pixels apart. */
export function labelStep(band: number, minGap = 56): number {
    return Math.max(1, Math.ceil(minGap / Math.max(1, band)));
}

export function linePath(points: [number, number][]): string {
    return points.map(([x, y], index) => `${index === 0 ? 'M' : 'L'}${x.toFixed(1)} ${y.toFixed(1)}`).join(' ');
}

export interface Bar {
    path: string;
    dataset: number;
    index: number;
    value: number;
}

/** Bars grouped per label: one bar per dataset, capped at 56px wide, with rounded tops. */
export function barLayout(layout: ChartLayout, datasets: ChartDataset[], stacked = false): Bar[] {
    if (stacked) return stackedBarLayout(layout, datasets);
    const baseline = layout.y(0);
    const gap = 3;
    const group = Math.min(layout.band * 0.7, 56 * datasets.length + gap * (datasets.length - 1));
    const width = Math.max(1, (group - gap * (datasets.length - 1)) / Math.max(1, datasets.length));
    const bars: Bar[] = [];
    datasets.forEach((dataset, datasetIndex) => {
        dataset.data.forEach((value, index) => {
            const x = layout.centers[index] - group / 2 + datasetIndex * (width + gap);
            const top = layout.y(value);
            bars.push({ path: roundedTop(x, top, width, baseline - top), dataset: datasetIndex, index, value });
        });
    });
    return bars;
}

function stackedBarLayout(layout: ChartLayout, datasets: ChartDataset[]): Bar[] {
    const width = Math.max(1, Math.min(layout.band * 0.7, 56));
    const bands = stackBands(datasets);
    const bars: Bar[] = [];
    bands.forEach((band, datasetIndex) => {
        band.upper.forEach((upper, index) => {
            const value = datasets[datasetIndex].data[index] ?? 0;
            const top = layout.y(upper);
            const bottom = layout.y(band.lower[index]);
            const isTop = bands.slice(datasetIndex + 1).every((next) => next.upper[index] === upper);
            const x = layout.centers[index] - width / 2;
            const path = isTop
                ? roundedTop(x, top, width, bottom - top)
                : `M${x} ${bottom}V${top}H${x + width}V${bottom}Z`;
            bars.push({ path: bottom - top > 0 ? path : '', dataset: datasetIndex, index, value });
        });
    });
    return bars;
}

function roundedTop(x: number, y: number, width: number, height: number): string {
    if (height <= 0) return '';
    const r = Math.min(3, width / 2, height);
    return `M${x} ${y + height}V${y + r}Q${x} ${y} ${x + r} ${y}H${x + width - r}Q${x + width} ${y} ${x + width} ${y + r}V${y + height}Z`;
}

/** Line and area paths for a sparkline drawn in a `width` x `height` box with `pad` pixels around it. */
export function sparkline(series: number[], width: number, height: number, pad = 2) {
    const min = Math.min(...series);
    const max = Math.max(...series);
    const span = max - min || 1;
    const points = series.map((value, index): [number, number] => [
        series.length === 1 ? width / 2 : pad + (index / (series.length - 1)) * (width - pad * 2),
        series.length === 1 || max === min ? height / 2 : pad + (1 - (value - min) / span) * (height - pad * 2),
    ]);
    const line = linePath(points);
    const last = points[points.length - 1];
    const area =
        points.length > 1 ? `${line} L${last[0].toFixed(1)} ${height} L${points[0][0].toFixed(1)} ${height} Z` : '';
    return { line, area, points };
}

/** The index of the label band under an x coordinate of the plot, or null outside it. */
export function bandAt(layout: ChartLayout, x: number, count: number): number | null {
    if (count === 0 || x < layout.box.left || x > layout.box.width - layout.box.right) return null;
    return Math.min(count - 1, Math.max(0, Math.floor((x - layout.box.left) / layout.band)));
}

export interface Slice {
    path: string;
    index: number;
    value: number;
    fraction: number;
}

function point(cx: number, cy: number, radius: number, angle: number): string {
    return `${(cx + radius * Math.sin(angle)).toFixed(2)} ${(cy - radius * Math.cos(angle)).toFixed(2)}`;
}

/** Pie or doughnut slices, clockwise from the top; zero and negative values get no slice. `inner` is the hole's radius. */
export function pieSlices(values: number[], cx: number, cy: number, radius: number, inner = 0): Slice[] {
    const positive = values.map((value) => (Number.isFinite(value) ? Math.max(0, value) : 0));
    const total = positive.reduce((sum, value) => sum + value, 0);
    if (total <= 0) return [];
    const slices: Slice[] = [];
    let start = 0;
    positive.forEach((value, index) => {
        if (value <= 0) return;
        const fraction = value / total;
        const sweep = Math.min(fraction, 0.9999) * Math.PI * 2;
        const end = start + sweep;
        const large = sweep > Math.PI ? 1 : 0;
        const outer = `M${point(cx, cy, radius, start)}A${radius} ${radius} 0 ${large} 1 ${point(cx, cy, radius, end)}`;
        const path =
            inner > 0
                ? `${outer}L${point(cx, cy, inner, end)}A${inner} ${inner} 0 ${large} 0 ${point(cx, cy, inner, start)}Z`
                : `${outer}L${cx} ${cy}Z`;
        slices.push({ path, index, value, fraction });
        start += fraction * Math.PI * 2;
    });
    return slices;
}
