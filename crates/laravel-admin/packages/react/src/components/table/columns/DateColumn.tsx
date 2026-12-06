import { formatCell, formatDateIn, localizeWallDate } from '@laravel-admin/core';
import { useTimezone } from '../../../hooks/useTimezone';
import type { ColumnComponentProps } from '../../../registries';
import { Since } from './TextColumn';

export default function DateColumn({ column, value }: ColumnComponentProps) {
    const timezone = useTimezone(column.props.timezone);
    if (column.props.format === 'since') return <Since value={value} />;
    const format = column.props.format === 'date' ? 'date' : 'datetime';
    const wall = formatDateIn(value, format, timezone);
    const text = wall === null ? formatCell(value) : localizeWallDate(wall);
    return text === '' ? <span className="text-admin-text-muted/60">&mdash;</span> : <>{text}</>;
}
