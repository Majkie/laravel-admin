import { badgeColor, formatCell } from '@laravel-admin/core';
import type { BadgeColor } from '@laravel-admin/core';
import type { ColumnComponentProps } from '../../../registries';

const tones: Record<BadgeColor, string> = {
    gray: 'bg-admin-badge-gray-bg text-admin-badge-gray-fg',
    green: 'bg-admin-badge-green-bg text-admin-badge-green-fg',
    yellow: 'bg-admin-badge-yellow-bg text-admin-badge-yellow-fg',
    red: 'bg-admin-badge-red-bg text-admin-badge-red-fg',
    blue: 'bg-admin-badge-blue-bg text-admin-badge-blue-fg',
};

export default function BadgeColumn({ column, value }: ColumnComponentProps) {
    const text = formatCell(value);
    if (text === '') return <span className="text-admin-text-muted/60">&mdash;</span>;

    return (
        <span
            className={`inline-flex items-center rounded-md px-1.5 py-0.5 text-xs font-medium ${tones[badgeColor(column.props.colors, value)]}`}
        >
            {text}
        </span>
    );
}
