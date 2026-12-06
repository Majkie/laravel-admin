import DOMPurify from 'dompurify';
import { marked } from 'marked';
import { useMemo } from 'react';
import { proseClasses } from '../form/fields/EditorToolbar';
import { cn } from '../../lib/utils';

interface MarkdownProps {
    source: string;
    html?: boolean;
}

export default function Markdown({ source, html = false }: MarkdownProps) {
    const clean = useMemo(
        () => DOMPurify.sanitize(html ? source : (marked.parse(source, { async: false, gfm: true }) as string)),
        [source, html],
    );

    return <div className={cn(proseClasses, 'max-w-prose')} dangerouslySetInnerHTML={{ __html: clean }} />;
}
