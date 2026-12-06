import { PlusIcon, Trash2Icon } from 'lucide-react';
import { useId, useRef, useState } from 'react';
import type { FieldComponentProps } from '../../../registries';
import Button from '../../Button';
import { Input } from '../../ui/input';
import FieldWrapper from './FieldWrapper';
import { t } from '@laravel-admin/core';

interface Pair {
    id: number;
    key: string;
    value: string;
}

/** Rows of key and value, which are saved as one object. A blank key is dropped, a repeated one keeps its last value. */
export default function KeyValue({ field, value, error, onChange, onBlur, disabled, pending }: FieldComponentProps) {
    const id = useId();
    const counter = useRef(0);
    const entries = typeof value === 'object' && value !== null && !Array.isArray(value) ? Object.entries(value) : [];
    const [pairs, setPairs] = useState<Pair[]>(() =>
        entries.map(([key, entry]) => ({ id: counter.current++, key, value: String(entry ?? '') })),
    );
    const max = typeof field.props.maxItems === 'number' ? field.props.maxItems : null;
    const keyLabel = typeof field.props.keyLabel === 'string' ? field.props.keyLabel : t('common.key');
    const valueLabel = typeof field.props.valueLabel === 'string' ? field.props.valueLabel : t('common.value');
    const addLabel = typeof field.props.addLabel === 'string' ? field.props.addLabel : t('field.add_row');

    function commit(next: Pair[]) {
        setPairs(next);
        onChange(
            Object.fromEntries(
                next.filter((pair) => pair.key.trim() !== '').map((pair) => [pair.key.trim(), pair.value]),
            ),
        );
    }
    const edit = (pair: Pair, change: Partial<Pair>) =>
        commit(pairs.map((entry) => (entry === pair ? { ...entry, ...change } : entry)));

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
            <div role="group" aria-labelledby={`${id}-label`} className="flex flex-col gap-2" onBlur={onBlur}>
                {pairs.map((pair, index) => (
                    <div key={pair.id} className="flex items-center gap-2">
                        <Input
                            aria-label={`${keyLabel} ${index + 1}`}
                            placeholder={keyLabel}
                            value={pair.key}
                            disabled={disabled}
                            onChange={(event) => edit(pair, { key: event.target.value })}
                        />
                        <Input
                            aria-label={`${valueLabel} ${index + 1}`}
                            placeholder={valueLabel}
                            value={pair.value}
                            disabled={disabled}
                            onChange={(event) => edit(pair, { value: event.target.value })}
                        />
                        <Button
                            variant="ghost"
                            size="icon-sm"
                            aria-label={t('field.remove_row', { number: index + 1 })}
                            disabled={disabled}
                            onClick={() => commit(pairs.filter((entry) => entry !== pair))}
                        >
                            <Trash2Icon aria-hidden />
                        </Button>
                    </div>
                ))}
                <div>
                    <Button
                        variant="secondary"
                        size="sm"
                        disabled={disabled || (max !== null && pairs.length >= max)}
                        onClick={() => setPairs([...pairs, { id: counter.current++, key: '', value: '' }])}
                    >
                        <PlusIcon aria-hidden />
                        {addLabel}
                    </Button>
                </div>
            </div>
        </FieldWrapper>
    );
}
