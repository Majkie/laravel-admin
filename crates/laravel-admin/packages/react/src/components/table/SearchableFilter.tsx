import type { TableFilter } from '@laravel-admin/core';
import { useId } from 'react';
import Combobox from '../form/fields/Combobox';
import { t } from '@laravel-admin/core';

export interface SearchableFilterProps {
    filter: TableFilter;
    /** The chosen key as text, or null when the filter was cleared. */
    onChange: (value: string | null) => void;
}

/** A relationship filter that searches the server as the user types, for tables too big to list every option. */
export default function SearchableFilter({ filter, onChange }: SearchableFilterProps) {
    const id = useId();

    return (
        <div className="w-56">
            <Combobox
                id={id}
                ariaLabel={filter.label}
                options={filter.options}
                optionsUrl={filter.optionsUrl}
                value={filter.value === null ? [] : [filter.value]}
                onChange={(selected) => onChange(selected.length === 0 ? null : String(selected[0]))}
                placeholder={t('table.all_of', { label: filter.label.toLowerCase() })}
                className="bg-card"
            />
        </div>
    );
}
