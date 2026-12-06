import { Link } from '@inertiajs/react';
import type { BadgeColor, Field } from '@laravel-admin/core';
import {
    badgeColor,
    createRegistry,
    entryItems,
    entryText,
    entryUrl,
    formatDateIn,
    isBlank,
    isTruthy,
    localizeWallDate,
    relativeTime,
    scalarString,
    t,
} from '@laravel-admin/core';
import { CheckIcon, CopyIcon, XIcon } from 'lucide-react';
import { lazy, Suspense, useEffect, useState } from 'react';
import type { ComponentType } from 'react';
import { useTimezone } from '../../hooks/useTimezone';
import { Icon } from '../../icons';
import { cn } from '../../lib/utils';
import { Skeleton } from '../ui/skeleton';

const Markdown = lazy(() => import('./Markdown'));

export interface EntryProps {
    field: Field;
    value: unknown;
}

export const entries = createRegistry<ComponentType<EntryProps>>('infolist entry');

const tones: Record<BadgeColor, string> = {
    gray: 'bg-admin-badge-gray-bg text-admin-badge-gray-fg',
    green: 'bg-admin-badge-green-bg text-admin-badge-green-fg',
    yellow: 'bg-admin-badge-yellow-bg text-admin-badge-yellow-fg',
    red: 'bg-admin-badge-red-bg text-admin-badge-red-fg',
    blue: 'bg-admin-badge-blue-bg text-admin-badge-blue-fg',
};

const iconTones: Record<string, string> = {
    gray: 'text-muted-foreground',
    green: 'text-green-600 dark:text-green-400',
    yellow: 'text-yellow-600 dark:text-yellow-400',
    red: 'text-destructive',
    blue: 'text-blue-600 dark:text-blue-400',
};

export function Empty({ text }: { text?: string | null }) {
    return <span className="text-muted-foreground">{text || '—'}</span>;
}

function CopyButton({ text }: { text: string }) {
    const [copied, setCopied] = useState(false);
    return (
        <button
            type="button"
            aria-label={copied ? t('common.copied') : t('widgets.copy_named', { value: text })}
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

function Since({ value }: { value: unknown }) {
    const [now, setNow] = useState<number | null>(null);
    useEffect(() => {
        setNow(Date.now());
    }, []);
    const exact = typeof value === 'string' ? value : '';
    return (
        <time dateTime={exact} title={exact}>
            {(now === null ? null : relativeTime(value, now)) ?? exact}
        </time>
    );
}

function Linked({ href, newTab, children }: { href: string; newTab: boolean; children: string }) {
    const internal = href.startsWith('/') && !newTab;
    return internal ? (
        <Link href={href} className="underline underline-offset-4">
            {children}
        </Link>
    ) : (
        <a href={href} target={newTab ? '_blank' : undefined} rel="noreferrer" className="underline underline-offset-4">
            {children}
        </a>
    );
}

function TextEntry({ field, value }: EntryProps) {
    const { props } = field;
    const timezone = useTimezone(props.timezone);
    const placeholder = field.placeholder;
    if (isBlank(value)) return <Empty text={placeholder} />;

    if (props.content === 'markdown' || props.content === 'html') {
        return (
            <Suspense fallback={<Skeleton className="h-16 w-full max-w-prose" />}>
                <Markdown source={scalarString(value)} html={props.content === 'html'} />
            </Suspense>
        );
    }
    if (props.format === 'since') return <Since value={value} />;

    const items = entryItems(props, value);
    const format = props.format === 'date' || props.format === 'datetime' ? props.format : null;
    const texts = items.map((item) => {
        const zoned = format ? formatDateIn(item, format, timezone) : null;
        return zoned ? localizeWallDate(zoned) : entryText(props, item);
    });
    const palette = props.colors;

    if (props.badge === true) {
        return (
            <span className="flex flex-wrap gap-1.5">
                {items.map((item, index) => (
                    <span
                        key={`${texts[index]}-${index}`}
                        className={cn(
                            'inline-flex items-center rounded-md px-1.5 py-0.5 text-xs font-medium',
                            tones[badgeColor(palette, item)],
                        )}
                    >
                        {texts[index]}
                    </span>
                ))}
            </span>
        );
    }

    if (props.bulleted === true && items.length > 1) {
        return (
            <ul className="list-disc ps-5">
                {texts.map((text, index) => (
                    <li key={`${text}-${index}`}>{text}</li>
                ))}
            </ul>
        );
    }

    const text = texts.join(', ');
    const href = items.length === 1 ? entryUrl(props, items[0]) : null;
    return (
        <span className={cn(props.bold === true && 'font-semibold', props.wrap === true && 'whitespace-pre-wrap')}>
            {href ? (
                <Linked href={href} newTab={props.newTab === true}>
                    {text}
                </Linked>
            ) : (
                text
            )}
            {props.copyable === true && <CopyButton text={text} />}
        </span>
    );
}

function BooleanEntry({ field, value }: EntryProps) {
    if (value === null || value === undefined) return <Empty text={field.placeholder} />;
    const yes = isTruthy(value);
    const Mark = yes ? CheckIcon : XIcon;
    const on = typeof field.props.onLabel === 'string' ? field.props.onLabel : t('common.yes');
    const off = typeof field.props.offLabel === 'string' ? field.props.offLabel : t('common.no');
    return (
        <span className="inline-flex items-center gap-1.5">
            <Mark className={cn('size-4', yes ? iconTones.green : iconTones.red)} aria-hidden />
            {yes ? on : off}
        </span>
    );
}

function IconEntry({ field, value }: EntryProps) {
    if (isBlank(value)) return <Empty text={field.placeholder} />;
    const key = scalarString(value);
    const palette = (field.props.colors ?? {}) as Record<string, string>;
    if (field.props.boolean === true) return <BooleanEntry field={{ ...field, props: {} }} value={value} />;
    const icons = (field.props.icons ?? {}) as Record<string, string>;
    return (
        <span
            role="img"
            aria-label={key}
            title={key}
            className={cn('inline-flex', iconTones[palette[key] ?? 'gray'] ?? iconTones.gray)}
        >
            <Icon name={icons[key]} className="size-5" />
        </span>
    );
}

function ImageEntry({ field, value }: EntryProps) {
    const urls = entryItems(field.props, value).filter((url): url is string => typeof url === 'string' && url !== '');
    if (urls.length === 0) return <Empty text={field.placeholder} />;
    const size = typeof field.props.size === 'number' ? field.props.size : 96;
    return (
        <span className="flex flex-wrap gap-2">
            {urls.map((url) => (
                <img
                    key={url}
                    src={url}
                    alt=""
                    loading="lazy"
                    style={{ width: size, height: size }}
                    className={cn(
                        'shrink-0 border bg-muted object-cover',
                        field.props.shape === 'circle' ? 'rounded-full' : 'rounded-lg',
                    )}
                />
            ))}
        </span>
    );
}

function ColorEntry({ field, value }: EntryProps) {
    if (typeof value !== 'string' || value === '') return <Empty text={field.placeholder} />;
    return (
        <span className="inline-flex items-center gap-2">
            <span
                aria-hidden
                style={{ backgroundColor: value }}
                className="size-4 shrink-0 rounded-full border border-black/10"
            />
            <span className="font-mono text-xs">{value}</span>
            {field.props.copyable === true && <CopyButton text={value} />}
        </span>
    );
}

function KeyValueEntry({ field, value }: EntryProps) {
    const pairs =
        value && typeof value === 'object' && !Array.isArray(value)
            ? Object.entries(value as Record<string, unknown>)
            : [];
    if (pairs.length === 0) return <Empty text={field.placeholder} />;
    const keyLabel = typeof field.props.keyLabel === 'string' ? field.props.keyLabel : t('common.key');
    const valueLabel = typeof field.props.valueLabel === 'string' ? field.props.valueLabel : t('common.value');
    return (
        <table className="w-full max-w-xl text-sm">
            <thead>
                <tr className="text-start text-xs text-muted-foreground">
                    <th scope="col" className="py-1 pe-4 font-medium">
                        {keyLabel}
                    </th>
                    <th scope="col" className="py-1 font-medium">
                        {valueLabel}
                    </th>
                </tr>
            </thead>
            <tbody className="divide-y">
                {pairs.map(([key, item]) => (
                    <tr key={key}>
                        <td className="py-1.5 pe-4 font-mono text-xs">{key}</td>
                        <td className="py-1.5">{entryText({}, item)}</td>
                    </tr>
                ))}
            </tbody>
        </table>
    );
}

entries.register('text-entry', TextEntry);
entries.register('boolean-entry', BooleanEntry);
entries.register('icon-entry', IconEntry);
entries.register('image-entry', ImageEntry);
entries.register('color-entry', ColorEntry);
entries.register('key-value-entry', KeyValueEntry);
