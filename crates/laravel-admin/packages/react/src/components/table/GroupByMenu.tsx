import type { TableGrouping } from '@laravel-admin/core';
import { Layers } from 'lucide-react';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../ui/select';
import { t } from '@laravel-admin/core';

const NONE = 'none';

interface GroupByMenuProps {
    grouping: TableGrouping;
    onChange: (column: string) => void;
}

/** Chooses the column the rows are grouped by, or no grouping. */
export default function GroupByMenu({ grouping, onChange }: GroupByMenuProps) {
    return (
        <Select value={grouping.active ?? NONE} onValueChange={onChange}>
            <SelectTrigger
                aria-label={t('table.group_by')}
                className={`bg-card ${grouping.active === null ? 'text-muted-foreground' : 'border-foreground/30 font-medium'}`}
            >
                <Layers className="size-4" aria-hidden />
                <SelectValue />
            </SelectTrigger>
            <SelectContent position="popper">
                <SelectItem value={NONE}>{t('table.no_grouping')}</SelectItem>
                {grouping.options.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                        {t('table.group_by_option', { label: option.label.toLowerCase() })}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}
