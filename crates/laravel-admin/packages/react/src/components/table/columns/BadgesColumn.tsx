import { formatCell, t } from '@laravel-admin/core';
import type { ColumnComponentProps } from '../../../registries';

const DEFAULT_MAX = 3;

/** A list of labels as gray badges, showing the first `props.max` and `+N` for the rest. */
export default function BadgesColumn({ column, value }: ColumnComponentProps) {
    const labels = Array.isArray(value) ? value.map(formatCell).filter((label) => label !== '') : [];
    if (labels.length === 0) return <span className="text-admin-text-muted/60">&mdash;</span>;

    const max = typeof column.props.max === 'number' ? column.props.max : DEFAULT_MAX;
    const hidden = labels.slice(max);

    return (
        <span className="flex flex-wrap items-center gap-1">
            {labels.slice(0, max).map((label, index) => (
                <span
                    key={`${label}-${index}`}
                    className="inline-flex items-center rounded-md border px-1.5 py-0.5 text-xs font-medium text-muted-foreground"
                >
                    {label}
                </span>
            ))}
            {hidden.length > 0 && (
                <span className="text-xs text-admin-text-muted" title={hidden.join(', ')}>
                    +{hidden.length}
                    <span className="sr-only">{t('column.more', { items: hidden.join(', ') })}</span>
                </span>
            )}
        </span>
    );
}
