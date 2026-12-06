import { usePage } from '@inertiajs/react';
import {
    checkFile,
    discardUpload,
    formatBytes,
    isUploadToken,
    moveEntry,
    t,
    uploadedValues,
    uploadFile,
} from '@laravel-admin/core';
import type { AdminShared } from '@laravel-admin/core';
import {
    ChevronDown,
    ChevronUp,
    File as FileIcon,
    GripVertical,
    LoaderCircle,
    TriangleAlert,
    Upload,
    X,
} from 'lucide-react';
import { useEffect, useId, useRef, useState } from 'react';
import type { ClipboardEvent, DragEvent, KeyboardEvent } from 'react';
import { cn } from '../../../lib/utils';
import type { FieldComponentProps } from '../../../registries';
import { Button } from '../../ui/button';
import FieldWrapper, { describedBy } from './FieldWrapper';

interface Item {
    id: string;
    value: string | null;
    name: string;
    size: number | null;
    url: string | null;
    image: boolean;
    status: 'ready' | 'uploading' | 'error';
    progress: number;
    error: string | null;
}

interface StoredFile {
    path: string;
    name?: string;
    url?: string | null;
}

let counter = 0;
const nextId = () => `upload-${(counter += 1)}`;
const IMAGE_NAME = /\.(png|jpe?g|gif|webp|avif|bmp)$/i;

function storedItems(value: unknown, files: StoredFile[], imageField: boolean): Item[] {
    return uploadedValues(value).map((path) => {
        const known = files.find((file) => file.path === path);
        const name = known?.name ?? path.split('/').pop() ?? path;
        return {
            id: nextId(),
            value: path,
            name: isUploadToken(path) ? t('upload.uploaded_file') : name,
            size: null,
            url: known?.url ?? null,
            image: imageField || IMAGE_NAME.test(name),
            status: 'ready',
            progress: 1,
            error: null,
        };
    });
}

function readyValues(items: Item[]): string[] {
    return items.flatMap((item) => (item.status === 'ready' && item.value ? [item.value] : []));
}

/** A dropzone that uploads each file as soon as it is dropped, picked or pasted, with progress and a thumbnail. */
export default function FileUpload({ field, value, error, onChange, onBlur, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const props = field.props;
    const { admin } = usePage<{ admin: AdminShared }>().props;
    const uploadUrl = admin.uploadUrl ?? '/-/uploads';
    const multiple = props.multiple === true;
    const imageField = field.type === 'image-upload';
    const preview = props.imagePreview !== false && (imageField || props.imagePreview === true);
    const reorderable = multiple && props.reorderable === true;
    const maxSize = typeof props.maxSize === 'number' ? props.maxSize : null;
    const minSize = typeof props.minSize === 'number' ? props.minSize : null;
    const maxFiles = typeof props.maxFiles === 'number' ? props.maxFiles : null;
    const acceptedTypes = Array.isArray(props.acceptedTypes) ? (props.acceptedTypes as string[]) : [];
    const stored = Array.isArray(props.files) ? (props.files as StoredFile[]) : [];

    const [items, setItems] = useState<Item[]>(() => storedItems(value, stored, imageField));
    const [dragging, setDragging] = useState(false);
    const [notice, setNotice] = useState<string | null>(null);
    const [dragged, setDragged] = useState<string | null>(null);
    const input = useRef<HTMLInputElement>(null);
    const controllers = useRef(new Map<string, AbortController>());
    const itemsRef = useRef(items);
    const announced = useRef(JSON.stringify(uploadedValues(value)));

    const commit = (next: Item[]) => {
        itemsRef.current = next;
        setItems(next);
        const values = readyValues(next);
        announced.current = JSON.stringify(values);
        onChange(multiple ? values : (values[0] ?? null));
    };

    useEffect(() => {
        const incoming = JSON.stringify(uploadedValues(value));
        if (incoming === announced.current) return;
        announced.current = incoming;
        const next = [
            ...storedItems(value, stored, imageField),
            ...itemsRef.current.filter((item) => item.status !== 'ready'),
        ];
        itemsRef.current = next;
        setItems(next);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [value]);

    useEffect(
        () => () => {
            for (const controller of controllers.current.values()) controller.abort();
            for (const item of itemsRef.current) {
                if (item.url?.startsWith('blob:')) URL.revokeObjectURL(item.url);
            }
        },
        [],
    );

    const patch = (itemId: string, changes: Partial<Item>) => {
        const next = itemsRef.current.map((item) => (item.id === itemId ? { ...item, ...changes } : item));
        itemsRef.current = next;
        setItems(next);
        return next;
    };

    const release = (item: Item) => {
        controllers.current.get(item.id)?.abort();
        controllers.current.delete(item.id);
        if (item.url?.startsWith('blob:')) URL.revokeObjectURL(item.url);
        if (item.value && isUploadToken(item.value)) void discardUpload(uploadUrl, item.value);
    };

    const remove = (item: Item) => {
        release(item);
        commit(itemsRef.current.filter((candidate) => candidate.id !== item.id));
        setNotice(null);
        input.current?.focus();
    };

    const start = (file: File, item: Item) => {
        const controller = new AbortController();
        controllers.current.set(item.id, controller);
        uploadFile({
            url: uploadUrl,
            file,
            maxSize,
            acceptedTypes,
            signal: controller.signal,
            onProgress: (fraction) => patch(item.id, { progress: fraction }),
        })
            .then((uploaded) => {
                controllers.current.delete(item.id);
                if (!itemsRef.current.some((candidate) => candidate.id === item.id)) {
                    void discardUpload(uploadUrl, uploaded.token);
                    return;
                }
                patch(item.id, { value: uploaded.token, status: 'ready', progress: 1 });
                commit(itemsRef.current);
            })
            .catch((failure: unknown) => {
                controllers.current.delete(item.id);
                if (failure instanceof DOMException && failure.name === 'AbortError') return;
                patch(item.id, {
                    status: 'error',
                    error: failure instanceof Error ? failure.message : t('upload.failed'),
                });
            });
    };

    const add = (incoming: File[]) => {
        if (disabled || incoming.length === 0) return;
        setNotice(null);
        let files = multiple ? incoming : incoming.slice(0, 1);
        let current = itemsRef.current;
        if (!multiple) {
            for (const item of current) release(item);
            current = [];
        } else if (maxFiles !== null) {
            const room = Math.max(0, maxFiles - current.filter((item) => item.status !== 'error').length);
            if (files.length > room) {
                setNotice(room === 0 ? t('upload.no_more') : t('upload.room', { count: room }));
                files = files.slice(0, room);
            }
        }
        const created = files.map((file) => {
            const problem = checkFile(file, { maxSize, minSize, acceptedTypes });
            const isImage = file.type.startsWith('image/') && file.type !== 'image/svg+xml';
            const item: Item = {
                id: nextId(),
                value: null,
                name: file.name,
                size: file.size,
                url: preview && isImage ? URL.createObjectURL(file) : null,
                image: isImage,
                status: problem ? 'error' : 'uploading',
                progress: 0,
                error: problem,
            };
            return { file, item };
        });
        const next = [...current, ...created.map(({ item }) => item)];
        itemsRef.current = next;
        setItems(next);
        if (!multiple) commit(next);
        for (const { file, item } of created) {
            if (item.status === 'uploading') start(file, item);
        }
    };

    const onDrop = (event: DragEvent) => {
        event.preventDefault();
        setDragging(false);
        add(Array.from(event.dataTransfer.files));
    };

    const onPaste = (event: ClipboardEvent) => {
        const files = Array.from(event.clipboardData.files);
        if (files.length === 0) return;
        event.preventDefault();
        add(files);
    };

    const reorder = (from: number, to: number) => {
        const target = itemsRef.current[to];
        if (!target) return;
        commit(moveEntry(itemsRef.current, from, to));
    };

    const onItemKey = (event: KeyboardEvent, index: number, item: Item) => {
        if (event.key === 'Delete' || event.key === 'Backspace') {
            event.preventDefault();
            remove(item);
        } else if (reorderable && event.altKey && event.key === 'ArrowUp') {
            event.preventDefault();
            reorder(index, index - 1);
        } else if (reorderable && event.altKey && event.key === 'ArrowDown') {
            event.preventDefault();
            reorder(index, index + 1);
        }
    };

    const full = !multiple ? false : maxFiles !== null && items.length >= maxFiles;
    const hints = [
        acceptedTypes.length > 0
            ? acceptedTypes.map((type) => type.replace('/*', '').replace(/^\./, '').toUpperCase()).join(', ')
            : null,
        maxSize !== null ? t('upload.up_to', { size: formatBytes(maxSize * 1024) }) : null,
        multiple && maxFiles !== null ? t('upload.max_files', { count: maxFiles }) : null,
    ].filter(Boolean);
    const busy = items.some((item) => item.status === 'uploading');

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={error}
            pending={pending}
            group
        >
            <div className="flex flex-col gap-3" role="group" aria-labelledby={`${id}-label`} onPaste={onPaste}>
                <input
                    ref={input}
                    id={id}
                    name={field.name}
                    type="file"
                    multiple={multiple}
                    accept={acceptedTypes.length > 0 ? acceptedTypes.join(',') : undefined}
                    disabled={disabled}
                    className="sr-only"
                    tabIndex={-1}
                    aria-hidden
                    onChange={(event) => {
                        add(Array.from(event.target.files ?? []));
                        event.target.value = '';
                    }}
                />
                {!(full && multiple) && (
                    <button
                        type="button"
                        disabled={disabled}
                        aria-describedby={describedBy(id, error, field.helperText)}
                        aria-invalid={error ? true : undefined}
                        onClick={() => input.current?.click()}
                        onBlur={onBlur}
                        onDragEnter={(event) => {
                            event.preventDefault();
                            if (!disabled) setDragging(true);
                        }}
                        onDragOver={(event) => {
                            event.preventDefault();
                            if (!disabled) setDragging(true);
                        }}
                        onDragLeave={(event) => {
                            if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setDragging(false);
                        }}
                        onDrop={onDrop}
                        className={cn(
                            'flex w-full flex-col items-center justify-center gap-1.5 rounded-lg border-2 border-dashed border-input bg-transparent px-4 py-6 text-center transition-colors outline-none dark:bg-input/30',
                            'hover:bg-accent/50 focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50',
                            dragging && 'border-primary bg-primary/5',
                            error && 'border-destructive',
                        )}
                    >
                        <span className="flex size-9 items-center justify-center rounded-full bg-muted text-muted-foreground">
                            <Upload className="size-4" aria-hidden />
                        </span>
                        <span className="text-sm font-medium">
                            {dragging ? t('upload.drop') : multiple ? t('upload.drop_files') : t('upload.drop_file')}
                        </span>
                        <span className="text-xs text-muted-foreground">
                            {hints.length > 0 ? `${hints.join(' · ')} · ` : ''}
                            {t('upload.paste')}
                        </span>
                    </button>
                )}

                {notice && (
                    <p role="status" className="text-sm text-muted-foreground">
                        {notice}
                    </p>
                )}

                {items.length > 0 && (
                    <ul className="flex flex-col gap-2" aria-label={t('upload.files_of', { label: field.label })}>
                        {items.map((item, index) => (
                            <li
                                key={item.id}
                                draggable={reorderable && !disabled && item.status === 'ready'}
                                onDragStart={() => setDragged(item.id)}
                                onDragEnd={() => setDragged(null)}
                                onDragOver={(event) => {
                                    if (dragged && dragged !== item.id) event.preventDefault();
                                }}
                                onDrop={(event) => {
                                    if (!dragged) return;
                                    event.preventDefault();
                                    const from = itemsRef.current.findIndex((candidate) => candidate.id === dragged);
                                    setDragged(null);
                                    if (from >= 0) reorder(from, index);
                                }}
                                onKeyDown={(event) => onItemKey(event, index, item)}
                                className={cn(
                                    'flex items-center gap-3 rounded-lg border bg-card p-2 text-card-foreground shadow-xs',
                                    item.status === 'error' && 'border-destructive/50',
                                    dragged === item.id && 'opacity-50',
                                )}
                            >
                                {reorderable && (
                                    <GripVertical
                                        className="size-4 shrink-0 cursor-grab text-muted-foreground"
                                        aria-hidden
                                    />
                                )}
                                <div className="flex size-12 shrink-0 items-center justify-center overflow-hidden rounded-md bg-muted text-muted-foreground">
                                    {item.url && item.image && preview ? (
                                        <img src={item.url} alt="" className="size-full object-cover" loading="lazy" />
                                    ) : item.status === 'error' ? (
                                        <TriangleAlert className="size-5 text-destructive" aria-hidden />
                                    ) : (
                                        <FileIcon className="size-5" aria-hidden />
                                    )}
                                </div>
                                <div className="flex min-w-0 flex-1 flex-col gap-1">
                                    <div className="flex items-baseline gap-2">
                                        {item.url && item.status === 'ready' && !item.url.startsWith('blob:') ? (
                                            <a
                                                href={item.url}
                                                target="_blank"
                                                rel="noreferrer"
                                                className="truncate text-sm font-medium underline-offset-4 outline-none hover:underline focus-visible:underline"
                                            >
                                                {item.name}
                                            </a>
                                        ) : (
                                            <span className="truncate text-sm font-medium">{item.name}</span>
                                        )}
                                        {item.size !== null && (
                                            <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                                                {formatBytes(item.size)}
                                            </span>
                                        )}
                                    </div>
                                    {item.status === 'uploading' && (
                                        <div
                                            role="progressbar"
                                            aria-label={t('upload.uploading_named', { name: item.name })}
                                            aria-valuemin={0}
                                            aria-valuemax={100}
                                            aria-valuenow={Math.round(item.progress * 100)}
                                            className="h-1.5 overflow-hidden rounded-full bg-muted"
                                        >
                                            <div
                                                className="h-full rounded-full bg-primary transition-[width] duration-150 motion-reduce:transition-none"
                                                style={{ width: `${Math.round(item.progress * 100)}%` }}
                                            />
                                        </div>
                                    )}
                                    {item.status === 'error' && (
                                        <p role="alert" className="text-xs text-destructive">
                                            {item.error}
                                        </p>
                                    )}
                                </div>
                                {item.status === 'uploading' && (
                                    <LoaderCircle
                                        className="size-4 shrink-0 animate-spin text-muted-foreground motion-reduce:animate-none"
                                        aria-hidden
                                    />
                                )}
                                {reorderable && item.status === 'ready' && (
                                    <div className="flex shrink-0 flex-col">
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon-xs"
                                            disabled={disabled || index === 0}
                                            aria-label={t('field.move_up', { title: item.name })}
                                            onClick={() => reorder(index, index - 1)}
                                        >
                                            <ChevronUp />
                                        </Button>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon-xs"
                                            disabled={disabled || index === items.length - 1}
                                            aria-label={t('field.move_down', { title: item.name })}
                                            onClick={() => reorder(index, index + 1)}
                                        >
                                            <ChevronDown />
                                        </Button>
                                    </div>
                                )}
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon-sm"
                                    disabled={disabled}
                                    aria-label={
                                        item.status === 'uploading'
                                            ? t('upload.cancel_named', { name: item.name })
                                            : t('field.remove_named', { title: item.name })
                                    }
                                    onClick={() => remove(item)}
                                >
                                    <X />
                                </Button>
                            </li>
                        ))}
                    </ul>
                )}
                <span className="sr-only" role="status" aria-live="polite">
                    {busy ? t('upload.uploading') : ''}
                </span>
            </div>
        </FieldWrapper>
    );
}
