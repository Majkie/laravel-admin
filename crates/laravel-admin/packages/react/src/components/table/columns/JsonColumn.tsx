import { useState } from 'react';
import type { ColumnComponentProps } from '../../../registries';
import Button from '../../Button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '../../ui/dialog';
import { t } from '@laravel-admin/core';

function isEmpty(value: unknown) {
    if (value === null || value === undefined) return true;
    if (Array.isArray(value)) return value.length === 0;
    return typeof value === 'object' && Object.keys(value as object).length === 0;
}

function summary(value: unknown) {
    if (Array.isArray(value)) return t('column.items', { count: value.length });
    if (value && typeof value === 'object') return Object.keys(value).slice(0, 3).join(', ');
    return String(value);
}

export default function JsonColumn({ column, value }: ColumnComponentProps) {
    const [open, setOpen] = useState(false);
    if (isEmpty(value)) return <span className="text-admin-text-muted/60">&mdash;</span>;

    return (
        <>
            <Button variant="ghost" size="sm" onClick={() => setOpen(true)} className="max-w-48 justify-start">
                <span className="truncate">{summary(value)}</span>
            </Button>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent className="sm:max-w-2xl">
                    <DialogHeader>
                        <DialogTitle>{column.label}</DialogTitle>
                        <DialogDescription className="sr-only">{t('column.json_value')}</DialogDescription>
                    </DialogHeader>
                    <pre className="max-h-[60vh] overflow-auto rounded-md border bg-muted/40 p-3 font-mono text-xs leading-relaxed whitespace-pre-wrap break-words">
                        {JSON.stringify(value, null, 2)}
                    </pre>
                </DialogContent>
            </Dialog>
        </>
    );
}
