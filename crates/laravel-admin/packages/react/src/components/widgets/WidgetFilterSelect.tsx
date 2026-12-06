import { usePage } from '@inertiajs/react';
import { widgetUrl, type WidgetFilterProps } from '@laravel-admin/core';
import { useContext } from 'react';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../ui/select';
import { WidgetsPropContext } from './context';
import { visitWidgets } from './reload';

/** A widget's own dropdown: changing it reloads only the prop that holds the widget. */
export default function WidgetFilterSelect({ filter, label }: { filter: WidgetFilterProps; label: string }) {
    const prop = useContext(WidgetsPropContext);
    const { url } = usePage();

    return (
        <Select
            value={filter.value}
            onValueChange={(value) => visitWidgets(widgetUrl(url, { [filter.param]: value }), prop)}
        >
            <SelectTrigger aria-label={label} className="h-8 w-auto min-w-32 bg-card text-xs">
                <SelectValue />
            </SelectTrigger>
            <SelectContent position="popper" align="end">
                {filter.options.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                        {option.label}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}
