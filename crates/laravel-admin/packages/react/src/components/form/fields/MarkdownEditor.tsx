import DOMPurify from 'dompurify';
import {
    Bold,
    Code,
    Code2,
    Heading2,
    Italic,
    Link as LinkIcon,
    List,
    ListOrdered,
    Minus,
    Quote,
    Strikethrough,
} from 'lucide-react';
import { marked } from 'marked';
import { useId, useMemo, useRef, useState } from 'react';
import type { KeyboardEvent } from 'react';
import { cn } from '../../../lib/utils';
import type { FieldComponentProps } from '../../../registries';
import { Textarea } from '../../ui/textarea';
import FieldWrapper, { describedBy } from './FieldWrapper';
import { proseClasses, Toolbar, toolbarNames } from './EditorToolbar';
import type { ToolbarButton } from './EditorToolbar';
import { t } from '@laravel-admin/core';

const TOOLS = [
    'bold',
    'italic',
    'strike',
    'link',
    'heading',
    'bulletList',
    'orderedList',
    'blockquote',
    'code',
    'codeBlock',
    'horizontalRule',
] as const;

type Tool = (typeof TOOLS)[number];

interface Edit {
    text: string;
    start: number;
    end: number;
}

function wrap(text: string, start: number, end: number, before: string, after: string, fallback: string): Edit {
    const selected = text.slice(start, end) || fallback;
    const inserted = `${before}${selected}${after}`;
    return {
        text: `${text.slice(0, start)}${inserted}${text.slice(end)}`,
        start: start + before.length,
        end: start + before.length + selected.length,
    };
}

function prefixLines(text: string, start: number, end: number, prefix: (index: number) => string): Edit {
    const from = text.lastIndexOf('\n', start - 1) + 1;
    const found = text.indexOf('\n', end);
    const to = found === -1 ? text.length : found;
    const lines = text
        .slice(from, to)
        .split('\n')
        .map((line, index) => `${prefix(index)}${line}`);
    const block = lines.join('\n');
    return { text: `${text.slice(0, from)}${block}${text.slice(to)}`, start: from, end: from + block.length };
}

function applyTool(tool: Tool, text: string, start: number, end: number): Edit {
    switch (tool) {
        case 'bold':
            return wrap(text, start, end, '**', '**', 'bold text');
        case 'italic':
            return wrap(text, start, end, '_', '_', 'italic text');
        case 'strike':
            return wrap(text, start, end, '~~', '~~', 'text');
        case 'code':
            return wrap(text, start, end, '`', '`', 'code');
        case 'codeBlock':
            return wrap(text, start, end, '\n```\n', '\n```\n', 'code');
        case 'link': {
            const edit = wrap(text, start, end, '[', '](https://)', 'link text');
            return { ...edit, start: edit.end + 2, end: edit.end + 10 };
        }
        case 'heading':
            return prefixLines(text, start, end, () => '## ');
        case 'bulletList':
            return prefixLines(text, start, end, () => '- ');
        case 'orderedList':
            return prefixLines(text, start, end, (index) => `${index + 1}. `);
        case 'blockquote':
            return prefixLines(text, start, end, () => '> ');
        case 'horizontalRule':
            return { text: `${text.slice(0, end)}\n\n---\n\n${text.slice(end)}`, start: end + 7, end: end + 7 };
    }
}

const SHORTCUTS: Record<string, Tool> = { b: 'bold', i: 'italic', k: 'link' };

/** A Markdown textarea with a toolbar and a live preview tab. The value is the Markdown, as typed. */
export default function MarkdownEditor({
    field,
    value,
    error,
    onChange,
    onBlur,
    disabled,
    pending,
}: FieldComponentProps) {
    const id = useId();
    const text = typeof value === 'string' ? value : '';
    const names = useMemo(() => toolbarNames(field.props.toolbar, TOOLS), [field.props.toolbar]);
    const rows = typeof field.props.rows === 'number' ? field.props.rows : 10;
    const [tab, setTab] = useState<'write' | 'preview'>('write');
    const area = useRef<HTMLTextAreaElement>(null);

    const preview = useMemo(
        () =>
            tab === 'preview' ? DOMPurify.sanitize(marked.parse(text, { async: false, gfm: true, breaks: false })) : '',
        [tab, text],
    );

    const run = (tool: Tool) => {
        const element = area.current;
        if (!element || disabled) return;
        const edit = applyTool(tool, element.value, element.selectionStart, element.selectionEnd);
        onChange(edit.text);
        requestAnimationFrame(() => {
            element.focus();
            element.setSelectionRange(edit.start, edit.end);
        });
    };

    const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
        if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
        const tool = SHORTCUTS[event.key.toLowerCase()];
        if (tool && names.includes(tool)) {
            event.preventDefault();
            run(tool);
        }
    };

    const icons: Record<Tool, Omit<ToolbarButton, 'name' | 'onPress'>> = {
        bold: { label: t('editor.bold'), icon: Bold },
        italic: { label: t('editor.italic'), icon: Italic },
        strike: { label: t('editor.strike'), icon: Strikethrough },
        link: { label: t('editor.link'), icon: LinkIcon },
        heading: { label: t('editor.heading'), icon: Heading2 },
        bulletList: { label: t('editor.bullet_list'), icon: List },
        orderedList: { label: t('editor.numbered_list'), icon: ListOrdered },
        blockquote: { label: t('editor.quote'), icon: Quote },
        code: { label: t('editor.inline_code'), icon: Code },
        codeBlock: { label: t('editor.code_block'), icon: Code2 },
        horizontalRule: { label: t('editor.divider'), icon: Minus },
    };

    const tabClass = (active: boolean) =>
        cn(
            'rounded-md px-2.5 py-1 text-xs font-medium transition-colors outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50',
            active ? 'bg-background text-foreground shadow-xs' : 'text-muted-foreground hover:text-foreground',
        );

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={error}
            pending={pending}
        >
            <div
                className={cn(
                    'overflow-hidden rounded-md border border-input bg-transparent shadow-xs transition-[color,box-shadow] dark:bg-input/30',
                    'focus-within:border-ring focus-within:ring-[3px] focus-within:ring-ring/50',
                    error && 'border-destructive ring-destructive/20 dark:ring-destructive/40',
                )}
            >
                <div className="flex flex-wrap items-center justify-between gap-1 border-b bg-muted/40 pe-1">
                    {tab === 'write' ? (
                        <Toolbar
                            label={t('editor.formatting', { label: field.label })}
                            buttons={names.map((name) => ({
                                name,
                                ...icons[name as Tool],
                                disabled,
                                onPress: () => run(name as Tool),
                            }))}
                        />
                    ) : (
                        <span className="px-3 text-xs text-muted-foreground">Preview</span>
                    )}
                    <div role="tablist" aria-label="Editor mode" className="flex gap-0.5 rounded-lg bg-muted p-0.5">
                        <button
                            type="button"
                            role="tab"
                            aria-selected={tab === 'write'}
                            aria-controls={`${id}-panel`}
                            className={tabClass(tab === 'write')}
                            onClick={() => setTab('write')}
                        >
                            {t('editor.write')}
                        </button>
                        <button
                            type="button"
                            role="tab"
                            aria-selected={tab === 'preview'}
                            aria-controls={`${id}-panel`}
                            className={tabClass(tab === 'preview')}
                            onClick={() => setTab('preview')}
                        >
                            {t('editor.preview')}
                        </button>
                    </div>
                </div>
                <div id={`${id}-panel`} role="tabpanel">
                    {tab === 'write' ? (
                        <Textarea
                            ref={area}
                            id={id}
                            name={field.name}
                            rows={rows}
                            value={text}
                            disabled={disabled}
                            placeholder={field.placeholder ?? undefined}
                            maxLength={typeof field.props.maxLength === 'number' ? field.props.maxLength : undefined}
                            aria-invalid={error ? true : undefined}
                            aria-describedby={describedBy(id, error, field.helperText)}
                            className="rounded-none border-0 font-mono text-sm shadow-none focus-visible:ring-0 dark:bg-transparent"
                            onChange={(event) => onChange(event.target.value)}
                            onKeyDown={onKeyDown}
                            onBlur={onBlur}
                        />
                    ) : text.trim() === '' ? (
                        <p className="px-3 py-2 text-sm text-muted-foreground" style={{ minHeight: `${rows * 1.6}em` }}>
                            {t('editor.nothing_to_preview')}
                        </p>
                    ) : (
                        <div
                            className={cn('px-3 py-2', proseClasses)}
                            style={{ minHeight: `${rows * 1.6}em` }}
                            dangerouslySetInnerHTML={{ __html: preview }}
                        />
                    )}
                </div>
            </div>
        </FieldWrapper>
    );
}
