import { Link } from '@inertiajs/react';
import type { BadgeColor, TableAction } from '@laravel-admin/core';
import { actionColor } from '@laravel-admin/core';
import type { ComponentProps, Ref } from 'react';
import { cn } from '../../lib/utils';
import { buttonVariants } from '../ui/button';
import IconTooltip from '../ui/icon-tooltip';
import ActionIcon from './ActionIcon';

const tones: Record<BadgeColor, string> = {
    gray: 'text-muted-foreground hover:text-foreground',
    green: 'text-admin-badge-green-fg hover:text-admin-badge-green-fg',
    yellow: 'text-admin-badge-yellow-fg hover:text-admin-badge-yellow-fg',
    red: 'text-destructive hover:bg-destructive/10 hover:text-destructive',
    blue: 'text-admin-badge-blue-fg hover:text-admin-badge-blue-fg',
};

export function actionClasses(action: TableAction, className = '') {
    return cn(buttonVariants({ variant: 'ghost', size: 'sm' }), 'px-2', tones[actionColor(action.color)], className);
}

export interface ActionButtonProps {
    action: TableAction;
    /** Link target, for link actions. */
    url?: string | null;
    /** Called when a non-link action is activated; receives the button to return focus to. */
    onRun: (opener: HTMLElement) => void;
    disabled?: boolean;
    className?: string;
    ref?: Ref<HTMLButtonElement>;
    role?: ComponentProps<'button'>['role'];
    /** Honors the action's `iconOnly`: shows just the icon, with the label as tooltip. Tables pass it. */
    compact?: boolean;
}

/** A text button with the action's icon and color; a link for link actions. */
export default function ActionButton({
    action,
    url,
    onRun,
    disabled,
    className,
    ref,
    role,
    compact = false,
}: ActionButtonProps) {
    const iconOnly = compact && action.iconOnly && action.icon !== null;
    const classes = actionClasses(action, cn(iconOnly && 'size-8 px-0', className));
    const content = iconOnly ? (
        <ActionIcon name={action.icon} />
    ) : (
        <>
            <ActionIcon name={action.icon} />
            {action.label}
        </>
    );
    const label = iconOnly ? action.label : undefined;
    if (action.link && url) {
        return (
            <IconTooltip label={label}>
                <Link href={url} role={role} aria-label={label} className={classes}>
                    {content}
                </Link>
            </IconTooltip>
        );
    }
    return (
        <IconTooltip label={label}>
            <button
                ref={ref}
                type="button"
                role={role}
                disabled={disabled}
                onClick={(event) => onRun(event.currentTarget)}
                aria-label={label}
                className={classes}
            >
                {content}
            </button>
        </IconTooltip>
    );
}
