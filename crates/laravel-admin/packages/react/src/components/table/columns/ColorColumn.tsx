import { CheckIcon, CopyIcon } from 'lucide-react';
import { useState } from 'react';
import type { ColumnComponentProps } from '../../../registries';
import { t } from '@laravel-admin/core';

/** A swatch of the color and its code. */
export default function ColorColumn({ column, value }: ColumnComponentProps) {
    const [copied, setCopied] = useState(false);
    if (typeof value !== 'string' || value === '') return <span className="text-muted-foreground/60">&mdash;</span>;

    return (
        <span className="inline-flex items-center gap-2">
            <span
                aria-hidden
                style={{ backgroundColor: value }}
                className="size-4 shrink-0 rounded-full border border-black/10"
            />
            <span className="font-mono text-xs">{value}</span>
            {column.props.copyable === true && (
                <button
                    type="button"
                    aria-label={copied ? t('common.copied') : t('widgets.copy_named', { value })}
                    onClick={() => {
                        void navigator.clipboard?.writeText(value);
                        setCopied(true);
                        window.setTimeout(() => setCopied(false), 1500);
                    }}
                    className="rounded-sm p-0.5 text-muted-foreground outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50"
                >
                    {copied ? (
                        <CheckIcon className="size-3.5" aria-hidden />
                    ) : (
                        <CopyIcon className="size-3.5" aria-hidden />
                    )}
                </button>
            )}
        </span>
    );
}
