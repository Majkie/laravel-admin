import type { ColumnComponentProps } from '../../../registries';
import { cn } from '../../../lib/utils';

/** The image at the cell's URL, square or circular. */
export default function ImageColumn({ column, value }: ColumnComponentProps) {
    const fallback = typeof column.props.fallback === 'string' ? column.props.fallback : null;
    const source = typeof value === 'string' && value !== '' ? value : fallback;
    if (source === null) return <span className="text-muted-foreground/60">&mdash;</span>;
    const size = typeof column.props.size === 'number' ? column.props.size : 32;

    return (
        <img
            src={source}
            alt=""
            width={size}
            height={size}
            loading="lazy"
            style={{ width: size, height: size }}
            className={cn(
                'shrink-0 border bg-muted object-cover',
                column.props.shape === 'circle' ? 'rounded-full' : 'rounded-md',
            )}
        />
    );
}
