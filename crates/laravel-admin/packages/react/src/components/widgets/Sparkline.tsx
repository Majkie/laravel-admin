import { chartColor, textColor } from './colors';
import { formatNumber, sparkline, type WidgetColor } from '@laravel-admin/core';

interface SparklineProps {
    series: number[];
    color: WidgetColor;
}

const WIDTH = 120;
const HEIGHT = 36;

/** A decorative line of recent values; the values are repeated as text for assistive technology. */
export default function Sparkline({ series, color }: SparklineProps) {
    if (series.length === 0) return null;
    const { line, area, points } = sparkline(series, WIDTH, HEIGHT);
    const stroke = chartColor(color);
    const last = points[points.length - 1];

    return (
        <>
            <svg
                viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
                preserveAspectRatio="none"
                className={`block h-9 w-full overflow-visible ${textColor[color]}`}
                aria-hidden
                focusable="false"
            >
                {area && <path d={area} fill={stroke} opacity={0.12} />}
                <path
                    d={line}
                    fill="none"
                    stroke={stroke}
                    strokeWidth={2}
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    vectorEffect="non-scaling-stroke"
                />
                {points.length === 1 && <circle cx={last[0]} cy={last[1]} r={2} fill={stroke} />}
            </svg>
            <span className="sr-only">Recent values: {series.map(formatNumber).join(', ')}</span>
        </>
    );
}
