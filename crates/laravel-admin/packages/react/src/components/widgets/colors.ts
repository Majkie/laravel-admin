import type { WidgetColor } from '@laravel-admin/core';

/** Text color classes by name; the badge foregrounds are tuned for both themes. */
export const textColor: Record<WidgetColor, string> = {
    accent: 'text-brand',
    gray: 'text-admin-badge-gray-fg',
    green: 'text-admin-badge-green-fg',
    yellow: 'text-admin-badge-yellow-fg',
    red: 'text-admin-badge-red-fg',
    blue: 'text-admin-badge-blue-fg',
};

/** The CSS color for strokes and fills. */
export function chartColor(color: WidgetColor): string {
    return `var(--admin-chart-${color})`;
}
