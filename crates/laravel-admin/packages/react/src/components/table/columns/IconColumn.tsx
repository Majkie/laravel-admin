import { isTruthy, scalarString, t } from '@laravel-admin/core';
import { CheckIcon, XIcon } from 'lucide-react';
import { Icon } from '../../../icons';
import type { ColumnComponentProps } from '../../../registries';
import { cn } from '../../../lib/utils';

const colors: Record<string, string> = {
    gray: 'text-muted-foreground',
    green: 'text-green-600 dark:text-green-400',
    yellow: 'text-yellow-600 dark:text-yellow-400',
    red: 'text-destructive',
    blue: 'text-blue-600 dark:text-blue-400',
};

/** An icon for the value: by the column's `icons`, or a check and a cross for a boolean. */
export default function IconColumn({ column, value }: ColumnComponentProps) {
    if (value === null || value === undefined || value === '')
        return <span className="text-muted-foreground/60">&mdash;</span>;
    const key = scalarString(value);
    const palette = (column.props.colors ?? {}) as Record<string, string>;

    if (column.props.boolean === true) {
        const yes = isTruthy(value);
        const Mark = yes ? CheckIcon : XIcon;
        return (
            <span
                role="img"
                aria-label={yes ? t('common.yes') : t('common.no')}
                className={yes ? colors.green : colors.red}
            >
                <Mark className="size-4" aria-hidden />
            </span>
        );
    }
    const icons = (column.props.icons ?? {}) as Record<string, string>;
    return (
        <span
            role="img"
            aria-label={key}
            title={key}
            className={cn('inline-flex', colors[palette[key] ?? 'gray'] ?? colors.gray)}
        >
            <Icon name={icons[key]} className="size-4" />
        </span>
    );
}
