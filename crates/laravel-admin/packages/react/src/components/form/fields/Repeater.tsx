import { blankItem, errorsWithin, fieldStatus, t } from '@laravel-admin/core';
import type { FormSchema } from '@laravel-admin/core';
import { ArrowDownIcon, ArrowUpIcon, PlusIcon, Trash2Icon } from 'lucide-react';
import { useId, useMemo, useRef, useState } from 'react';
import type { FieldComponentProps } from '../../../registries';
import Button from '../../Button';
import FormLayout from '../FormLayout';
import type { FormField } from '../useLiveForm';
import FieldWrapper from './FieldWrapper';

const EMPTY: FormSchema = { fields: [] };

/** The fields of one item, with their conditions evaluated against the item's own values. */
function itemFields(schema: FormSchema, values: Record<string, unknown>): FormField[] {
    return schema.fields.flatMap((field) => {
        const status = fieldStatus(field, values);
        return status.hidden
            ? []
            : [{ field: { ...field, required: status.required }, disabled: status.disabled, pending: false }];
    });
}

/** A list of items that each hold the same fields. Errors of the items show under their own fields. */
export default function Repeater({ field, value, error, errors, onChange, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const schema = field.schema ?? EMPTY;
    const items = useMemo(() => (Array.isArray(value) ? (value as Record<string, unknown>[]) : []), [value]);
    const counter = useRef(0);
    const [ids, setIds] = useState<number[]>(() => items.map(() => counter.current++));
    // A value replaced from outside (a reset) has no ids of its own yet.
    const keys = ids.length === items.length ? ids : items.map((_, index) => ids[index] ?? counter.current++);

    const min = typeof field.props.minItems === 'number' ? field.props.minItems : 0;
    const max = typeof field.props.maxItems === 'number' ? field.props.maxItems : null;
    const reorderable = field.props.reorderable !== false;
    const addLabel = typeof field.props.addLabel === 'string' ? field.props.addLabel : t('field.add_item');
    const labelField = typeof field.props.itemLabel === 'string' ? field.props.itemLabel : null;
    const own = errorsWithin(errors ?? {}, field.name);

    function commit(nextItems: Record<string, unknown>[], nextIds: number[]) {
        setIds(nextIds);
        onChange(nextItems);
    }
    function move(index: number, to: number) {
        const next = [...items];
        const nextIds = [...keys];
        next.splice(to, 0, ...next.splice(index, 1));
        nextIds.splice(to, 0, ...nextIds.splice(index, 1));
        commit(next, nextIds);
    }

    return (
        <FieldWrapper
            id={id}
            label={field.label}
            required={field.required}
            helperText={field.helperText}
            error={
                error && !Object.keys(own).some((path) => errors?.[`${field.name}.${path}`] === error)
                    ? error
                    : undefined
            }
            pending={pending}
            group
        >
            <ul role="group" aria-labelledby={`${id}-label`} className="flex flex-col gap-3">
                {items.map((item, index) => {
                    const named = labelField ? item[labelField] : null;
                    const title =
                        typeof named === 'string' && named !== '' ? named : t('field.item', { number: index + 1 });
                    return (
                        <li key={keys[index]} className="rounded-lg border bg-muted/20">
                            <div className="flex items-center gap-1 border-b px-3 py-1.5">
                                <span className="min-w-0 flex-1 truncate text-sm font-medium">{title}</span>
                                {reorderable && (
                                    <>
                                        <Button
                                            variant="ghost"
                                            size="icon-sm"
                                            aria-label={t('field.move_up', { title })}
                                            disabled={disabled || index === 0}
                                            onClick={() => move(index, index - 1)}
                                        >
                                            <ArrowUpIcon aria-hidden />
                                        </Button>
                                        <Button
                                            variant="ghost"
                                            size="icon-sm"
                                            aria-label={t('field.move_down', { title })}
                                            disabled={disabled || index === items.length - 1}
                                            onClick={() => move(index, index + 1)}
                                        >
                                            <ArrowDownIcon aria-hidden />
                                        </Button>
                                    </>
                                )}
                                <Button
                                    variant="ghost"
                                    size="icon-sm"
                                    aria-label={t('field.remove_named', { title })}
                                    disabled={disabled || items.length <= min}
                                    onClick={() =>
                                        commit(
                                            items.filter((_, position) => position !== index),
                                            keys.filter((_, position) => position !== index),
                                        )
                                    }
                                >
                                    <Trash2Icon aria-hidden />
                                </Button>
                            </div>
                            <div className="p-3 sm:p-4">
                                <FormLayout
                                    schema={schema}
                                    fields={itemFields(schema, item).map((entry) => ({
                                        ...entry,
                                        disabled: entry.disabled || Boolean(disabled),
                                    }))}
                                    values={item}
                                    errors={errorsWithin(own, String(index))}
                                    onChange={(name, next) =>
                                        commit(
                                            items.map((entry, position) =>
                                                position === index ? { ...entry, [name]: next } : entry,
                                            ),
                                            keys,
                                        )
                                    }
                                />
                            </div>
                        </li>
                    );
                })}
                {items.length === 0 && <li className="text-sm text-muted-foreground">No items yet.</li>}
            </ul>
            <div>
                <Button
                    variant="secondary"
                    size="sm"
                    disabled={disabled || (max !== null && items.length >= max)}
                    onClick={() => commit([...items, blankItem(schema.fields)], [...keys, counter.current++])}
                >
                    <PlusIcon aria-hidden />
                    {addLabel}
                </Button>
            </div>
        </FieldWrapper>
    );
}
