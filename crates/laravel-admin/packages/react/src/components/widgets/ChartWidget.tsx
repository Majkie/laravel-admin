import type { ChartProps } from '@laravel-admin/core';
import {
    areaPath,
    bandAt,
    barLayout,
    chartIsEmpty,
    chartLayout,
    datasetColor,
    formatCompact,
    formatNumber,
    isRound,
    labelStep,
    linePath,
    pieSlices,
    stackBands,
    t,
    type ChartDataset,
    type ChartLayout,
    widgetProps,
} from '@laravel-admin/core';
import { useEffect, useId, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import type { WidgetComponentProps } from '../../registries';
import { chartColor } from './colors';
import WidgetFilterSelect from './WidgetFilterSelect';

const DEFAULT_HEIGHT = 240;
const INITIAL_WIDTH = 600;

function useElementWidth<T extends HTMLElement>(initial: number) {
    const ref = useRef<T>(null);
    const [width, setWidth] = useState(initial);

    useEffect(() => {
        const element = ref.current;
        if (!element) return;
        const update = () => setWidth(Math.round(element.getBoundingClientRect().width) || initial);
        update();
        const observer = new ResizeObserver(update);
        observer.observe(element);
        return () => observer.disconnect();
    }, [initial]);

    return [ref, width] as const;
}

function Tooltip({
    title,
    rows,
    style,
}: {
    title: string;
    rows: { label: string; value: number; color: string }[];
    style?: React.CSSProperties;
}) {
    return (
        <div
            aria-hidden
            style={style}
            className="pointer-events-none absolute z-10 min-w-32 rounded-lg border border-admin-border bg-admin-surface px-3 py-2 text-xs shadow-admin"
        >
            <p className="mb-1 font-medium text-admin-text">{title}</p>
            {rows.map((row) => (
                <p key={row.label} className="flex items-center justify-between gap-4 text-admin-text-muted">
                    <span className="inline-flex items-center gap-1.5">
                        <span className="size-2 shrink-0 rounded-full" style={{ background: row.color }} />
                        {row.label}
                    </span>
                    <span className="font-medium text-admin-text tabular-nums">{formatNumber(row.value)}</span>
                </p>
            ))}
        </div>
    );
}

function Cartesian({
    props,
    width,
    active,
    setActive,
}: {
    props: ChartProps;
    width: number;
    active: number | null;
    setActive: (index: number | null) => void;
}) {
    const { kind, labels, datasets, stacked = false, height = DEFAULT_HEIGHT } = props;
    const layout: ChartLayout = chartLayout(labels, datasets, width, height, stacked);
    const { box } = layout;
    const step = labelStep(layout.band);
    const bands = stacked ? stackBands(datasets) : null;
    const color = (dataset: ChartDataset, index: number) => chartColor(datasetColor(dataset, index));

    const select = (event: PointerEvent<SVGSVGElement>) => {
        const rect = event.currentTarget.getBoundingClientRect();
        setActive(bandAt(layout, event.clientX - rect.left, labels.length));
    };

    const tooltipLeft = active === null ? 0 : layout.centers[active];
    const flip = tooltipLeft > width * 0.6;

    return (
        <div className="relative">
            <svg
                width={width}
                height={height}
                viewBox={`0 0 ${width} ${height}`}
                className="block max-w-full touch-pan-y select-none"
                aria-hidden
                focusable="false"
                onPointerMove={select}
                onPointerDown={select}
                onPointerLeave={() => setActive(null)}
            >
                {layout.ticks.map((tick) => (
                    <g key={tick.value}>
                        <line
                            x1={box.left}
                            x2={width - box.right}
                            y1={tick.y}
                            y2={tick.y}
                            className="stroke-admin-border"
                            strokeDasharray={tick.value === 0 ? undefined : '3 4'}
                        />
                        <text
                            x={box.left - 8}
                            y={tick.y}
                            textAnchor="end"
                            dominantBaseline="middle"
                            className="fill-admin-text-muted text-[11px] tabular-nums"
                        >
                            {formatCompact(tick.value)}
                        </text>
                    </g>
                ))}

                {active !== null && (
                    <rect
                        x={box.left + layout.band * active}
                        y={box.top}
                        width={layout.band}
                        height={height - box.top - box.bottom}
                        className="fill-admin-muted"
                        opacity={0.7}
                    />
                )}

                {labels.map(
                    (label, index) =>
                        index % step === 0 && (
                            <text
                                key={`${label}-${index}`}
                                x={layout.centers[index]}
                                y={height - 8}
                                textAnchor="middle"
                                className="fill-admin-text-muted text-[11px]"
                            >
                                {label}
                            </text>
                        ),
                )}

                {kind === 'bar'
                    ? barLayout(layout, datasets, stacked).map((bar) => (
                          <path
                              key={`${bar.dataset}-${bar.index}`}
                              d={bar.path}
                              fill={color(datasets[bar.dataset], bar.dataset)}
                              opacity={active === null || active === bar.index ? 1 : 0.55}
                          />
                      ))
                    : datasets.map((dataset, datasetIndex) => {
                          const stroke = color(dataset, datasetIndex);
                          const upper = (bands ? bands[datasetIndex].upper : dataset.data).map(
                              (value, index): [number, number] => [layout.centers[index], layout.y(value)],
                          );
                          const lower = (bands ? bands[datasetIndex].lower : dataset.data.map(() => 0)).map(
                              (value, index): [number, number] => [layout.centers[index], layout.y(value)],
                          );
                          const marked = labels.length <= 31 ? upper : [];
                          return (
                              <g key={`${dataset.label}-${datasetIndex}`}>
                                  {kind === 'area' && (
                                      <path d={areaPath(upper, lower)} fill={stroke} opacity={stacked ? 0.75 : 0.18} />
                                  )}
                                  <path
                                      d={linePath(upper)}
                                      fill="none"
                                      stroke={stroke}
                                      strokeWidth={2}
                                      strokeLinecap="round"
                                      strokeLinejoin="round"
                                  />
                                  {marked.map(([x, y], index) => (
                                      <circle
                                          key={index}
                                          cx={x}
                                          cy={y}
                                          r={active === index ? 5 : 3}
                                          fill={stroke}
                                          className="stroke-admin-surface"
                                          strokeWidth={2}
                                      />
                                  ))}
                              </g>
                          );
                      })}
            </svg>
            {active !== null && (
                <Tooltip
                    title={labels[active]}
                    rows={datasets.map((dataset, index) => ({
                        label: dataset.label,
                        value: dataset.data[active] ?? 0,
                        color: color(dataset, index),
                    }))}
                    style={{ top: 4, [flip ? 'right' : 'left']: flip ? width - tooltipLeft + 12 : tooltipLeft + 12 }}
                />
            )}
        </div>
    );
}

function Round({
    props,
    width,
    active,
    setActive,
}: {
    props: ChartProps;
    width: number;
    active: number | null;
    setActive: (index: number | null) => void;
}) {
    const { kind, labels, datasets, height = DEFAULT_HEIGHT } = props;
    const dataset = datasets[0];
    const size = Math.min(height, width);
    const radius = size / 2 - 6;
    const slices = pieSlices(dataset.data, size / 2, size / 2, radius, kind === 'doughnut' ? radius * 0.62 : 0);
    const total = dataset.data.reduce((sum, value) => sum + Math.max(0, value), 0);
    const color = (index: number) => chartColor(datasetColor({ label: '', data: [] }, index));

    return (
        <div className="flex flex-wrap items-center justify-center gap-x-8 gap-y-4">
            <svg
                width={size}
                height={size}
                viewBox={`0 0 ${size} ${size}`}
                aria-hidden
                focusable="false"
                className="block shrink-0"
                onPointerLeave={() => setActive(null)}
            >
                {slices.map((slice) => (
                    <path
                        key={slice.index}
                        d={slice.path}
                        fill={color(slice.index)}
                        className="stroke-admin-surface"
                        strokeWidth={2}
                        opacity={active === null || active === slice.index ? 1 : 0.55}
                        onPointerMove={() => setActive(slice.index)}
                        onPointerDown={() => setActive(slice.index)}
                    />
                ))}
                {kind === 'doughnut' && (
                    <g className="pointer-events-none" textAnchor="middle">
                        <text
                            x={size / 2}
                            y={size / 2 - 2}
                            className="fill-admin-text text-xl font-semibold tabular-nums"
                        >
                            {formatNumber(active === null ? total : (dataset.data[active] ?? 0))}
                        </text>
                        <text x={size / 2} y={size / 2 + 16} className="fill-admin-text-muted text-[11px]">
                            {active === null ? t('common.total') : labels[active]}
                        </text>
                    </g>
                )}
            </svg>
            <ul className="flex min-w-40 flex-col gap-1.5 text-sm" aria-hidden>
                {labels.map((label, index) => (
                    <li
                        key={`${label}-${index}`}
                        onPointerEnter={() => setActive(index)}
                        onPointerLeave={() => setActive(null)}
                        className="flex items-center justify-between gap-6 text-admin-text-muted"
                    >
                        <span className="inline-flex items-center gap-2">
                            <span className="size-2.5 shrink-0 rounded-full" style={{ background: color(index) }} />
                            {label}
                        </span>
                        <span className="font-medium text-admin-text tabular-nums">
                            {formatNumber(dataset.data[index] ?? 0)}
                            {total > 0 && (
                                <span className="ms-1.5 font-normal text-admin-text-muted">
                                    {Math.round(((dataset.data[index] ?? 0) / total) * 100)}%
                                </span>
                            )}
                        </span>
                    </li>
                ))}
            </ul>
        </div>
    );
}

/** Line, area, bar, pie and doughnut charts drawn as responsive SVG, with a data table for assistive technology. */
export default function ChartWidget({ widget }: WidgetComponentProps) {
    const props = widgetProps<ChartProps>(widget);
    const { kind, heading, description, labels, datasets, filter, empty: emptyText } = props;
    const headingId = useId();
    const [ref, width] = useElementWidth<HTMLDivElement>(INITIAL_WIDTH);
    const [active, setActive] = useState<number | null>(null);
    const round = isRound(kind);
    const empty = chartIsEmpty(props);

    const move = (event: KeyboardEvent<HTMLDivElement>) => {
        const last = labels.length - 1;
        const next: Record<string, number | null> = {
            ArrowRight: Math.min(last, (active ?? -1) + 1),
            ArrowDown: Math.min(last, (active ?? -1) + 1),
            ArrowLeft: Math.max(0, (active ?? labels.length) - 1),
            ArrowUp: Math.max(0, (active ?? labels.length) - 1),
            Home: 0,
            End: last,
            Escape: null,
        };
        if (event.key in next) {
            event.preventDefault();
            setActive(next[event.key]);
        }
    };

    return (
        <figure
            aria-labelledby={headingId}
            className="flex h-full flex-col gap-3 rounded-xl border border-admin-border bg-admin-surface p-5 shadow-admin"
        >
            <figcaption className="flex items-start justify-between gap-3">
                <div className="min-w-0">
                    <h2 id={headingId} className="text-sm font-semibold text-admin-text">
                        {heading}
                    </h2>
                    {description && <p className="mt-0.5 text-sm text-admin-text-muted">{description}</p>}
                </div>
                {filter && <WidgetFilterSelect filter={filter} label={t('widgets.range_label', { heading })} />}
            </figcaption>

            {empty ? (
                <p className="py-10 text-center text-sm text-admin-text-muted">{emptyText ?? t('widgets.no_data')}</p>
            ) : (
                <>
                    {!round && (
                        <div
                            className="flex min-h-5 flex-wrap items-center gap-x-4 gap-y-1 text-xs text-admin-text-muted"
                            aria-hidden
                        >
                            {datasets.map((dataset, index) => (
                                <span key={`${dataset.label}-${index}`} className="inline-flex items-center gap-1.5">
                                    <span
                                        className="size-2 shrink-0 rounded-full"
                                        style={{ background: chartColor(datasetColor(dataset, index)) }}
                                    />
                                    {dataset.label}
                                </span>
                            ))}
                        </div>
                    )}

                    <div
                        ref={ref}
                        tabIndex={0}
                        role="group"
                        aria-label={t('widgets.chart_label', { heading, kind })}
                        onKeyDown={move}
                        onBlur={() => setActive(null)}
                        className="w-full min-w-0 rounded-md focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-admin-ring"
                    >
                        {round ? (
                            <Round props={props} width={width} active={active} setActive={setActive} />
                        ) : (
                            <Cartesian props={props} width={width} active={active} setActive={setActive} />
                        )}
                    </div>

                    <div className="sr-only" aria-live="polite">
                        {active !== null &&
                            `${labels[active]}: ${datasets.map((dataset) => `${dataset.label} ${formatNumber(dataset.data[active] ?? 0)}`).join(', ')}`}
                    </div>
                    <table className="sr-only">
                        <caption>{heading}</caption>
                        <thead>
                            <tr>
                                <th scope="col">{t('widgets.category')}</th>
                                {datasets.map((dataset, index) => (
                                    <th key={`${dataset.label}-${index}`} scope="col">
                                        {dataset.label}
                                    </th>
                                ))}
                            </tr>
                        </thead>
                        <tbody>
                            {labels.map((label, index) => (
                                <tr key={`${label}-${index}`}>
                                    <th scope="row">{label}</th>
                                    {datasets.map((dataset, datasetIndex) => (
                                        <td key={datasetIndex}>{formatNumber(dataset.data[index] ?? 0)}</td>
                                    ))}
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </>
            )}
        </figure>
    );
}
