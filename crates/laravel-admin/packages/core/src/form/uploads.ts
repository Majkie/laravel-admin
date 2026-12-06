import { t } from '../i18n';
import { csrfHeaders } from './formState';

export const UPLOAD_PREFIX = 'upload:';

export interface UploadOptions {
    url: string;
    file: File;
    maxSize?: number | null;
    acceptedTypes?: string[];
    signal?: AbortSignal;
    onProgress?: (fraction: number) => void;
}

export interface UploadedFile {
    token: string;
    name: string;
    size: number;
    type: string | null;
}

export function isUploadToken(value: string): boolean {
    return value.startsWith(UPLOAD_PREFIX);
}

export function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    const units = ['KB', 'MB', 'GB'];
    let size = bytes / 1024;
    let unit = 0;
    while (size >= 1024 && unit < units.length - 1) {
        size /= 1024;
        unit += 1;
    }
    return `${size >= 10 || Number.isInteger(size) ? Math.round(size) : size.toFixed(1)} ${units[unit]}`;
}

export function acceptsFile(file: { name: string; type: string }, patterns: string[]): boolean {
    if (patterns.length === 0) return true;
    const name = file.name.toLowerCase();
    const type = file.type.toLowerCase();
    return patterns.some((raw) => {
        const pattern = raw.trim().toLowerCase();
        if (pattern.endsWith('/*')) {
            return type !== 'image/svg+xml' && type.startsWith(pattern.slice(0, -1));
        }
        if (pattern.includes('/')) return type === pattern;
        const extension = pattern.startsWith('.') ? pattern : `.${pattern}`;
        return name.endsWith(extension);
    });
}

export function checkFile(
    file: { name: string; type: string; size: number },
    options: { maxSize?: number | null; minSize?: number | null; acceptedTypes?: string[] },
): string | null {
    if (!acceptsFile(file, options.acceptedTypes ?? []))
        return t('upload.type_not_accepted', {}, 'This type of file is not accepted.');
    if (options.maxSize != null && file.size > options.maxSize * 1024) {
        return t(
            'upload.too_large',
            { size: formatBytes(options.maxSize * 1024) },
            'The file must not be larger than {size}.',
        );
    }
    if (options.minSize != null && file.size < options.minSize * 1024) {
        return t(
            'upload.too_small',
            { size: formatBytes(options.minSize * 1024) },
            'The file must be at least {size}.',
        );
    }
    return null;
}

export function moveEntry<T>(items: readonly T[], from: number, to: number): T[] {
    if (from === to || from < 0 || to < 0 || from >= items.length || to >= items.length) return [...items];
    const next = [...items];
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    return next;
}

export function uploadedValues(value: unknown): string[] {
    if (typeof value === 'string') return value === '' ? [] : [value];
    if (Array.isArray(value))
        return value.filter((entry): entry is string => typeof entry === 'string' && entry !== '');
    return [];
}

function failureMessage(request: XMLHttpRequest): string {
    try {
        const body = JSON.parse(request.responseText) as { errors?: Record<string, string[]>; message?: string };
        const first = Object.values(body.errors ?? {})[0]?.[0];
        if (first) return first;
        if (body.message) return body.message;
    } catch {
        // The answer was not JSON.
    }
    if (request.status === 413) return t('upload.server_too_large', {}, 'The file is too large for the server.');
    return t(
        'upload.failed_status',
        { status: request.status || t('upload.no_connection', {}, 'no connection') },
        'The upload failed ({status}).',
    );
}

export function uploadFile({
    url,
    file,
    maxSize,
    acceptedTypes,
    signal,
    onProgress,
}: UploadOptions): Promise<UploadedFile> {
    return new Promise((resolve, reject) => {
        const request = new XMLHttpRequest();
        const body = new FormData();
        body.append('file', file);
        if (maxSize != null) body.append('max_size', String(maxSize));
        if (acceptedTypes && acceptedTypes.length > 0) body.append('accept', acceptedTypes.join(','));

        request.open('POST', url);
        request.setRequestHeader('Accept', 'application/json');
        request.setRequestHeader('X-Requested-With', 'XMLHttpRequest');
        for (const [name, value] of Object.entries(csrfHeaders())) request.setRequestHeader(name, value);
        request.withCredentials = true;
        request.upload.onprogress = (event) => {
            if (event.lengthComputable) onProgress?.(event.loaded / event.total);
        };
        request.onload = () => {
            if (request.status >= 200 && request.status < 300) {
                try {
                    resolve(JSON.parse(request.responseText) as UploadedFile);
                } catch {
                    reject(new Error(t('upload.unexpected', {}, 'The server answered with something unexpected.')));
                }
            } else {
                reject(new Error(failureMessage(request)));
            }
        };
        request.onerror = () =>
            reject(new Error(t('upload.failed_connection', {}, 'The upload failed. Check your connection.')));
        request.onabort = () => reject(new DOMException('Cancelled', 'AbortError'));
        signal?.addEventListener('abort', () => request.abort(), { once: true });
        if (signal?.aborted) {
            reject(new DOMException('Cancelled', 'AbortError'));
            return;
        }
        request.send(body);
    });
}

export async function discardUpload(url: string, token: string): Promise<void> {
    await fetch(url, {
        method: 'DELETE',
        headers: {
            Accept: 'application/json',
            'Content-Type': 'application/json',
            'X-Requested-With': 'XMLHttpRequest',
            ...csrfHeaders(),
        },
        credentials: 'same-origin',
        body: JSON.stringify({ token }),
    }).catch(() => undefined);
}
