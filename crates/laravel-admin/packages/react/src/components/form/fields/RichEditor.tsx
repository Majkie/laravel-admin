import Placeholder from '@tiptap/extension-placeholder';
import { EditorContent, useEditor, useEditorState } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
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
    Redo2,
    Strikethrough,
    Underline,
    Undo2,
} from 'lucide-react';
import { useEffect, useId, useMemo, useState } from 'react';
import { cn } from '../../../lib/utils';
import type { FieldComponentProps } from '../../../registries';
import { Button } from '../../ui/button';
import { Input } from '../../ui/input';
import FieldWrapper, { describedBy } from './FieldWrapper';
import { proseClasses, Toolbar, toolbarNames } from './EditorToolbar';
import type { ToolbarButton } from './EditorToolbar';
import { t } from '@laravel-admin/core';

const TOOLS = [
    'bold',
    'italic',
    'underline',
    'strike',
    'link',
    'heading',
    'bulletList',
    'orderedList',
    'blockquote',
    'code',
    'codeBlock',
    'horizontalRule',
    'undo',
    'redo',
] as const;

/** A WYSIWYG editor, built on Tiptap, that holds HTML. The toolbar decides which formats exist. */
export default function RichEditor({ field, value, error, onChange, onBlur, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const names = useMemo(() => toolbarNames(field.props.toolbar, TOOLS), [field.props.toolbar]);
    const rows = typeof field.props.rows === 'number' ? field.props.rows : 8;
    const html = typeof value === 'string' ? value : '';
    const [linking, setLinking] = useState(false);
    const [href, setHref] = useState('');

    const editor = useEditor({
        immediatelyRender: false,
        editable: !disabled,
        content: html,
        extensions: [
            StarterKit.configure({
                bold: names.includes('bold') ? {} : false,
                italic: names.includes('italic') ? {} : false,
                underline: names.includes('underline') ? {} : false,
                strike: names.includes('strike') ? {} : false,
                code: names.includes('code') ? {} : false,
                codeBlock: names.includes('codeBlock') ? {} : false,
                blockquote: names.includes('blockquote') ? {} : false,
                heading: names.includes('heading') ? { levels: [2, 3] } : false,
                bulletList: names.includes('bulletList') ? {} : false,
                orderedList: names.includes('orderedList') ? {} : false,
                horizontalRule: names.includes('horizontalRule') ? {} : false,
                undoRedo: names.includes('undo') || names.includes('redo') ? {} : false,
                link: names.includes('link')
                    ? { openOnClick: false, autolink: true, HTMLAttributes: { rel: 'noopener noreferrer nofollow' } }
                    : false,
            }),
            Placeholder.configure({ placeholder: field.placeholder ?? '' }),
        ],
        editorProps: {
            attributes: {
                id,
                role: 'textbox',
                'aria-multiline': 'true',
                'aria-label': field.label,
                class: cn('px-3 py-2 outline-none', proseClasses),
                style: `min-height: ${rows * 1.6}em`,
            },
        },
        onUpdate: ({ editor: current }) => onChange(current.isEmpty ? '' : current.getHTML()),
        onBlur: () => onBlur?.(),
    });

    useEffect(() => {
        if (!editor) return;
        const current = editor.isEmpty ? '' : editor.getHTML();
        if (html !== current) editor.commands.setContent(html, { emitUpdate: false });
    }, [editor, html]);

    useEffect(() => {
        editor?.setEditable(!disabled);
    }, [editor, disabled]);

    const state = useEditorState({
        editor,
        selector: ({ editor: current }) => ({
            bold: current?.isActive('bold') ?? false,
            italic: current?.isActive('italic') ?? false,
            underline: current?.isActive('underline') ?? false,
            strike: current?.isActive('strike') ?? false,
            link: current?.isActive('link') ?? false,
            heading: current?.isActive('heading') ?? false,
            bulletList: current?.isActive('bulletList') ?? false,
            orderedList: current?.isActive('orderedList') ?? false,
            blockquote: current?.isActive('blockquote') ?? false,
            code: current?.isActive('code') ?? false,
            codeBlock: current?.isActive('codeBlock') ?? false,
            canUndo: current?.can().undo() ?? false,
            canRedo: current?.can().redo() ?? false,
        }),
    });

    const openLink = () => {
        if (!editor) return;
        setHref((editor.getAttributes('link').href as string | undefined) ?? '');
        setLinking(true);
    };

    const applyLink = () => {
        if (!editor) return;
        const target = href.trim();
        if (target === '') editor.chain().focus().extendMarkRange('link').unsetLink().run();
        else editor.chain().focus().extendMarkRange('link').setLink({ href: target }).run();
        setLinking(false);
    };

    const buttons: Record<(typeof TOOLS)[number], Omit<ToolbarButton, 'name'>> = {
        bold: {
            label: t('editor.bold'),
            icon: Bold,
            active: state?.bold,
            onPress: () => editor?.chain().focus().toggleBold().run(),
        },
        italic: {
            label: t('editor.italic'),
            icon: Italic,
            active: state?.italic,
            onPress: () => editor?.chain().focus().toggleItalic().run(),
        },
        underline: {
            label: t('editor.underline'),
            icon: Underline,
            active: state?.underline,
            onPress: () => editor?.chain().focus().toggleUnderline().run(),
        },
        strike: {
            label: t('editor.strike'),
            icon: Strikethrough,
            active: state?.strike,
            onPress: () => editor?.chain().focus().toggleStrike().run(),
        },
        link: { label: t('editor.link'), icon: LinkIcon, active: state?.link, onPress: openLink },
        heading: {
            label: t('editor.heading'),
            icon: Heading2,
            active: state?.heading,
            onPress: () => editor?.chain().focus().toggleHeading({ level: 2 }).run(),
        },
        bulletList: {
            label: t('editor.bullet_list'),
            icon: List,
            active: state?.bulletList,
            onPress: () => editor?.chain().focus().toggleBulletList().run(),
        },
        orderedList: {
            label: t('editor.numbered_list'),
            icon: ListOrdered,
            active: state?.orderedList,
            onPress: () => editor?.chain().focus().toggleOrderedList().run(),
        },
        blockquote: {
            label: t('editor.quote'),
            icon: Quote,
            active: state?.blockquote,
            onPress: () => editor?.chain().focus().toggleBlockquote().run(),
        },
        code: {
            label: t('editor.inline_code'),
            icon: Code,
            active: state?.code,
            onPress: () => editor?.chain().focus().toggleCode().run(),
        },
        codeBlock: {
            label: t('editor.code_block'),
            icon: Code2,
            active: state?.codeBlock,
            onPress: () => editor?.chain().focus().toggleCodeBlock().run(),
        },
        horizontalRule: {
            label: t('editor.divider'),
            icon: Minus,
            onPress: () => editor?.chain().focus().setHorizontalRule().run(),
        },
        undo: {
            label: t('editor.undo'),
            icon: Undo2,
            disabled: !state?.canUndo,
            onPress: () => editor?.chain().focus().undo().run(),
        },
        redo: {
            label: t('editor.redo'),
            icon: Redo2,
            disabled: !state?.canRedo,
            onPress: () => editor?.chain().focus().redo().run(),
        },
    };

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
                aria-describedby={describedBy(id, error, field.helperText)}
                className={cn(
                    'overflow-hidden rounded-md border border-input bg-transparent shadow-xs transition-[color,box-shadow] dark:bg-input/30',
                    'focus-within:border-ring focus-within:ring-[3px] focus-within:ring-ring/50',
                    error && 'border-destructive ring-destructive/20 dark:ring-destructive/40',
                    disabled && 'opacity-60',
                )}
            >
                <Toolbar
                    label={t('editor.formatting', { label: field.label })}
                    buttons={names.map((name) => ({ name, ...buttons[name as (typeof TOOLS)[number]] }))}
                />
                {linking && (
                    <form
                        className="flex items-center gap-2 border-b p-2"
                        onSubmit={(event) => {
                            event.preventDefault();
                            applyLink();
                        }}
                        onKeyDown={(event) => {
                            if (event.key === 'Escape') {
                                event.stopPropagation();
                                setLinking(false);
                                editor?.commands.focus();
                            }
                        }}
                    >
                        <Input
                            autoFocus
                            type="url"
                            value={href}
                            placeholder="https://example.com"
                            aria-label={t('editor.link_address')}
                            onChange={(event) => setHref(event.target.value)}
                        />
                        <Button type="submit" size="sm">
                            {href.trim() === '' ? t('editor.remove') : t('common.apply')}
                        </Button>
                    </form>
                )}
                <EditorContent editor={editor} />
            </div>
        </FieldWrapper>
    );
}
