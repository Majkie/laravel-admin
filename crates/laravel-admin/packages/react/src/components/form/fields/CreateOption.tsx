import type { CreateOptionConfig, Field, FieldOption } from '@laravel-admin/core';
import { CreateOptionError, createOptionOf, initialFormValues, postCreateOption, t } from '@laravel-admin/core';
import { LoaderCircle } from 'lucide-react';
import { useCallback, useMemo, useRef, useState, type ReactNode, type SyntheticEvent } from 'react';
import Button from '../../Button';
import FormLayout from '../FormLayout';
import useLiveForm from '../useLiveForm';
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from '../../ui/dialog';

interface CreateOptionDialogProps {
    config: CreateOptionConfig;
    onCreated: (option: FieldOption) => void;
    onClose: () => void;
}

function CreateOptionDialog({ config, onCreated, onClose }: CreateOptionDialogProps) {
    const schema = config.form;
    const [values, setValues] = useState(() => initialFormValues(schema.fields));
    const [liveErrors, setLiveErrors] = useState<Record<string, string | undefined>>({});
    const [errors, setErrors] = useState<Record<string, string | undefined>>({});
    const [message, setMessage] = useState<string | null>(null);
    const [processing, setProcessing] = useState(false);
    const live = useLiveForm({
        schema,
        values,
        setValue: (name, value) => setValues((current) => ({ ...current, [name]: value })),
        setError: (name, error) => setLiveErrors((current) => ({ ...current, [name]: error })),
    });

    async function submit(event: SyntheticEvent) {
        event.preventDefault();
        event.stopPropagation();
        if (processing) return;
        live.cancel();
        setProcessing(true);
        setMessage(null);
        try {
            onCreated(await postCreateOption(config.url, values));
        } catch (error) {
            setProcessing(false);
            if (error instanceof CreateOptionError) {
                setErrors(error.errors);
                setLiveErrors({});
                setMessage(Object.keys(error.errors).length > 0 ? null : error.message);
            } else {
                setMessage('Could not create it. Try again.');
            }
        }
    }

    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open && !processing) onClose();
            }}
        >
            <DialogContent
                className="gap-0 p-0 sm:max-w-lg"
                showCloseButton={false}
                aria-describedby={undefined}
                onKeyDown={(event) => event.stopPropagation()}
            >
                <form onSubmit={(event) => void submit(event)} noValidate>
                    <div className="flex flex-col gap-4 p-6">
                        <DialogHeader>
                            <DialogTitle>{config.label}</DialogTitle>
                        </DialogHeader>
                        <FormLayout
                            schema={schema}
                            fields={live.fields}
                            values={values}
                            errors={{ ...errors, ...liveErrors }}
                            onChange={live.change}
                            onBlur={live.blur}
                        />
                        {message && (
                            <p role="alert" className="text-sm text-destructive">
                                {message}
                            </p>
                        )}
                    </div>
                    <DialogFooter className="rounded-b-lg border-t bg-muted/40 px-6 py-3">
                        <Button variant="secondary" disabled={processing} onClick={onClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" disabled={processing}>
                            {processing && <LoaderCircle className="animate-spin motion-reduce:hidden" aria-hidden />}
                            {t('common.create')}
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}

export interface CreateOption {
    config: CreateOptionConfig | null;
    created: FieldOption[];
    start: () => void;
    dialog: ReactNode;
}

export function useCreateOption(field: Field, onCreated: (option: FieldOption) => void): CreateOption {
    const config = useMemo(() => createOptionOf(field), [field]);
    const [open, setOpen] = useState(false);
    const [created, setCreated] = useState<FieldOption[]>([]);
    const opener = useRef<HTMLElement | null>(null);
    const start = useCallback(() => {
        opener.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        setOpen(true);
    }, []);
    const close = useCallback(() => {
        setOpen(false);
        window.setTimeout(() => opener.current?.focus(), 0);
    }, []);

    return {
        config,
        created,
        start,
        dialog:
            open && config ? (
                <CreateOptionDialog
                    config={config}
                    onClose={close}
                    onCreated={(option) => {
                        setCreated((existing) => [...existing, option]);
                        onCreated(option);
                        close();
                    }}
                />
            ) : null,
    };
}
