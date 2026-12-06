import { Link } from '@inertiajs/react';
import {
    formatCell,
    formatDate,
    formatDateIn,
    formatValue,
    localizeWallDate,
    relativeTime,
    t,
    truncateText,
} from '@laravel-admin/core';
import { CheckIcon, CopyIcon } from 'lucide-react';
import { useEffect, useState } from 'react';
import { cn } from '../../../lib/utils';
import { useTimezone } from '../../../hooks/useTimezone';
import type { ColumnComponentProps } from '../../../registries';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '../../ui/tooltip';

const dash = <span className="text-muted-foreground/60">&mdash;</span>;

/**
 * "3 hours ago" for a timestamp. Until the page has mounted it shows the absolute time, so server and
 * browser render the same text; the exact time is the tooltip.
 */
export function Since({ value }: { value: unknown }) {
    const [now, setNow] = useState<number | null>(null);
    useEffect(() => {
        setNow(Date.now());
        const timer = window.setInterval(() => setNow(Date.now()), 60_000);
        return () => window.clearInterval(timer);
    }, []);
    const exact = formatDate(value, 'datetime') ?? formatCell(value);
    if (exact === '') return dash;
    const relative = now === null ? null : relativeTime(value, now);
    return (
        <time dateTime={typeof value === 'string' ? value : undefined} title={exact}>
            {relative ?? exact}
        </time>
    );
}

function CopyButton({ text }: { text: string }) {
    const [copied, setCopied] = useState(false);
    return (
        <button
            type="button"
            aria-label={copied ? t('common.copied') : t('common.copy')}
            onClick={() => {
                void navigator.clipboard?.writeText(text);
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1500);
            }}
            className="ms-1.5 inline-flex rounded-sm p-0.5 align-middle text-muted-foreground outline-none hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50"
        >
            {copied ? <CheckIcon className="size-3.5" aria-hidden /> : <CopyIcon className="size-3.5" aria-hidden />}
        </button>
    );
}

/** The cell's text, with the column's formatting, link, description and copy button. */
export default function TextColumn({ column, value, row }: ColumnComponentProps) {
    const { props } = column;
    const meta = row.meta?.[column.name];
    const format = props.format;
    const timezone = useTimezone(props.timezone);

    if (format === 'since') return <Since value={value} />;

    const wall = format === 'datetime' ? formatDateIn(value, 'datetime', timezone) : null;
    const formatted =
        format === 'date' || format === 'datetime'
            ? wall !== null
                ? localizeWallDate(wall)
                : (formatDate(value, format === 'date' ? 'date' : 'datetime') ?? formatCell(value))
            : (formatValue(props, value) ?? formatCell(value));
    if (formatted === '') return dash;

    const limit = typeof props.limit === 'number' ? props.limit : null;
    const { text, truncated } = truncateText(formatted, limit);
    const url = meta?.url;
    const description = meta?.description ?? (typeof props.description === 'string' ? props.description : undefined);

    let content = <>{text}</>;
    if (url) {
        const external = props.newTab === true;
        content = external ? (
            <a href={url} target="_blank" rel="noreferrer" className="underline-offset-4 hover:underline">
                {text}
            </a>
        ) : (
            <Link href={url} className="underline-offset-4 hover:underline">
                {text}
            </Link>
        );
    }
    if (truncated) {
        content = (
            <TooltipProvider>
                <Tooltip>
                    <TooltipTrigger asChild>
                        <span
                            tabIndex={0}
                            className="cursor-default rounded-sm outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
                        >
                            {content}
                        </span>
                    </TooltipTrigger>
                    <TooltipContent className="max-w-sm break-words">{formatted}</TooltipContent>
                </Tooltip>
            </TooltipProvider>
        );
    }

    return (
        <div className={cn(props.wrap === true ? 'max-w-md whitespace-normal' : undefined)}>
            <div>
                {content}
                {props.copyable === true && <CopyButton text={formatted} />}
            </div>
            {description && <div className="mt-0.5 text-xs font-normal text-muted-foreground">{description}</div>}
        </div>
    );
}
