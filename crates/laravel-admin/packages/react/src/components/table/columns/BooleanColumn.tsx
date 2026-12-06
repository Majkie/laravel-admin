import type { ColumnComponentProps } from '../../../registries';
import { t } from '@laravel-admin/core';

export default function BooleanColumn({ value }: ColumnComponentProps) {
    if (value === null || value === undefined) return <span className="text-admin-text-muted/60">&mdash;</span>;
    const yes = value === true || value === 1 || value === '1' || value === 'true';

    return (
        <span className={`inline-flex items-center gap-1.5 ${yes ? 'text-admin-text' : 'text-admin-text-muted'}`}>
            <svg
                viewBox="0 0 20 20"
                className="size-4 shrink-0"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.8"
                aria-hidden
            >
                {yes ? <path d="M4.5 10.5l3.5 3.5 7.5-8" /> : <path d="M6 6l8 8M14 6l-8 8" />}
            </svg>
            {yes ? t('common.yes') : t('common.no')}
        </span>
    );
}
