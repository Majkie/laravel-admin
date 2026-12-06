import { router } from '@inertiajs/react';
import DOMPurify from 'dompurify';
import { marked } from 'marked';
import { memo, useMemo, type MouseEvent } from 'react';
import { cn } from '../../lib/utils';
import { proseClasses } from '../form/fields/EditorToolbar';

const assistantProse = cn(
    proseClasses,
    'break-words [&>:first-child]:mt-0 [&>:last-child]:mb-0',
    '[&_h1]:text-base [&_h2]:text-base [&_h3]:text-sm',
    '[&_table]:my-2 [&_table]:block [&_table]:max-w-full [&_table]:overflow-x-auto [&_table]:text-xs',
    '[&_th]:border-b [&_th]:px-2 [&_th]:py-1.5 [&_th]:text-start [&_th]:font-medium [&_th]:whitespace-nowrap',
    '[&_td]:border-b [&_td]:px-2 [&_td]:py-1.5 [&_td]:align-top',
);

function follow(event: MouseEvent<HTMLDivElement>) {
    if (
        event.defaultPrevented ||
        event.button !== 0 ||
        event.metaKey ||
        event.ctrlKey ||
        event.shiftKey ||
        event.altKey
    ) {
        return;
    }
    const anchor = (event.target as HTMLElement).closest('a');
    const href = anchor?.getAttribute('href');
    if (!anchor || !href || href.startsWith('#')) return;
    event.preventDefault();
    const target = new URL(href, window.location.href);
    if (target.origin === window.location.origin) router.visit(target.pathname + target.search + target.hash);
    else window.open(target.href, '_blank', 'noopener,noreferrer');
}

function AssistantMarkdown({ source }: { source: string }) {
    const html = useMemo(
        () => DOMPurify.sanitize(marked.parse(source, { async: false, gfm: true, breaks: true }) as string),
        [source],
    );

    return <div className={assistantProse} onClick={follow} dangerouslySetInnerHTML={{ __html: html }} />;
}

export default memo(AssistantMarkdown);
