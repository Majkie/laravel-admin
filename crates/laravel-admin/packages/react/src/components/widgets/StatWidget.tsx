import type { StatProps } from '@laravel-admin/core';
import { statColor, statValue, trendLabel, widgetProps } from '@laravel-admin/core';
import type { WidgetComponentProps } from '../../registries';
import { textColor } from './colors';
import Sparkline from './Sparkline';

function TrendIcon({ trend }: { trend: 'up' | 'down' | 'flat' }) {
    return (
        <svg viewBox="0 0 16 16" className="size-3.5 shrink-0" fill="none" aria-hidden focusable="false">
            <path
                d={trend === 'up' ? 'M4 10l4-4 4 4' : trend === 'down' ? 'M4 6l4 4 4-4' : 'M3 8h10'}
                stroke="currentColor"
                strokeWidth={2}
                strokeLinecap="round"
                strokeLinejoin="round"
            />
        </svg>
    );
}

export default function StatWidget({ widget }: WidgetComponentProps) {
    const props = widgetProps<StatProps>(widget);
    const { label, value, description, trend, series } = props;
    const color = statColor(props);

    return (
        <div className="flex h-full flex-col gap-1 rounded-xl border border-admin-border bg-admin-surface p-5 shadow-admin">
            <p className="text-sm font-medium text-admin-text-muted">{label}</p>
            <p className="text-3xl font-semibold tracking-tight text-admin-text tabular-nums">{statValue(value)}</p>
            {(description || trend) && (
                <p className={`flex items-center gap-1 text-sm ${textColor[color]}`}>
                    {trend && (
                        <>
                            <TrendIcon trend={trend} />
                            <span className="sr-only">{trendLabel(trend)}: </span>
                        </>
                    )}
                    {description && <span className="min-w-0 text-pretty">{description}</span>}
                </p>
            )}
            {series && series.length > 0 && (
                <div className="mt-auto pt-3">
                    <Sparkline series={series} color={color} />
                </div>
            )}
        </div>
    );
}
