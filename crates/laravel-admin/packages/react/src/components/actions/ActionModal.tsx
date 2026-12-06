import type { FormSchema, TableAction } from '@laravel-admin/core';
import { hasWizard, initialFormValues, layoutNodes, t } from '@laravel-admin/core';
import { LoaderCircle } from 'lucide-react';
import { useRef, useState, type SyntheticEvent } from 'react';
import Button from '../Button';
import FormLayout from '../form/FormLayout';
import useLiveForm from '../form/useLiveForm';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '../ui/dialog';

export interface ActionModalProps {
    action: TableAction;
    /** What the form opens with, by field name; fields without one use their default. */
    values?: Record<string, unknown>;
    /** How many selected rows the action applies to; shown for bulk actions. */
    count?: number;
    processing?: boolean;
    /** Validation errors by field name, shown next to the fields. */
    errors?: Record<string, string | undefined>;
    /** The element to focus when the dialog closes. Defaults to the one focused when it opened. */
    opener?: HTMLElement | null;
    onSubmit: (data: Record<string, unknown>) => void;
    onClose: () => void;
}

const NO_FORM: FormSchema = { fields: [] };

/**
 * The confirmation and form dialog of an action. Mount it to open it, unmount it to close it.
 *
 * Its form reacts like a page's: conditions are evaluated as the user types, and live fields ask the action's
 * `form-state` endpoint.
 */
export default function ActionModal({
    action,
    values: initial,
    count,
    processing = false,
    errors = {},
    opener,
    onSubmit,
    onClose,
}: ActionModalProps) {
    const schema = action.form ?? NO_FORM;
    const [values, setValues] = useState(() => initialFormValues(schema.fields, initial));
    // Errors the server found while the user was still editing; they replace those of the last submit.
    const [liveErrors, setLiveErrors] = useState<Record<string, string | undefined>>({});
    const live = useLiveForm({
        schema,
        values,
        setValue: (name, value) => setValues((current) => ({ ...current, [name]: value })),
        setError: (name, message) => setLiveErrors((current) => ({ ...current, [name]: message })),
    });
    const previous = useRef(
        opener ??
            (typeof document !== 'undefined' && document.activeElement instanceof HTMLElement
                ? document.activeElement
                : null),
    );
    const stepped = hasWizard(layoutNodes(schema));
    const confirmation = action.confirmation;
    const description = confirmation?.description ?? null;
    const applies =
        count !== undefined && count > 0
            ? t(count === 1 ? 'action.applies_one' : 'action.applies_many', { count })
            : null;

    function submit(event: SyntheticEvent) {
        event.preventDefault();
        if (processing) return;
        live.cancel();
        onSubmit(values);
    }

    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open && !processing) onClose();
            }}
        >
            <DialogContent
                className={stepped ? 'gap-0 p-0 sm:max-w-2xl' : 'gap-0 p-0 sm:max-w-md'}
                showCloseButton={false}
                aria-describedby={description || applies ? undefined : ''}
                onCloseAutoFocus={(event) => {
                    event.preventDefault();
                    if (previous.current?.isConnected) previous.current.focus();
                }}
            >
                <form onSubmit={submit} noValidate>
                    <div className="flex flex-col gap-4 p-6">
                        <DialogHeader>
                            <DialogTitle>{confirmation?.heading ?? action.label}</DialogTitle>
                            {(description || applies) && (
                                <DialogDescription>
                                    {description}
                                    {description && applies && ' '}
                                    {applies}
                                </DialogDescription>
                            )}
                        </DialogHeader>
                        <FormLayout
                            schema={schema}
                            fields={live.fields}
                            values={values}
                            errors={{ ...errors, ...liveErrors }}
                            onChange={live.change}
                            onBlur={live.blur}
                            wizard={
                                stepped
                                    ? {
                                          validate: live.validate,
                                          busy: live.busy,
                                          settle: live.settle,
                                          submitLabel: confirmation?.confirmLabel ?? action.label,
                                          processing,
                                          submitVariant: action.color === 'red' ? 'danger' : 'primary',
                                          persist: false,
                                          cancel: (
                                              <Button variant="secondary" disabled={processing} onClick={onClose}>
                                                  {t('common.cancel')}
                                              </Button>
                                          ),
                                      }
                                    : undefined
                            }
                        />
                    </div>
                    {!stepped && (
                        <DialogFooter className="rounded-b-lg border-t bg-muted/40 px-6 py-3">
                            <Button variant="secondary" disabled={processing} onClick={onClose}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                variant={action.color === 'red' ? 'danger' : 'primary'}
                                disabled={processing}
                            >
                                {processing && <LoaderCircle className="animate-spin motion-reduce:hidden" />}
                                {confirmation?.confirmLabel ?? action.label}
                            </Button>
                        </DialogFooter>
                    )}
                </form>
            </DialogContent>
        </Dialog>
    );
}
