import { Link } from '@inertiajs/react';
import type { TableAction } from '@laravel-admin/core';
import { Ellipsis } from 'lucide-react';
import { useRef } from 'react';
import { Button } from '../ui/button';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '../ui/dropdown-menu';
import ActionIcon from './ActionIcon';
import { t } from '@laravel-admin/core';

export interface ActionMenuItem {
    action: TableAction;
    url?: string | null;
    values?: Record<string, unknown>;
}

export interface ActionMenuProps {
    items: ActionMenuItem[];
    label?: string;
    /** Called for a non-link item with the menu button, which regains focus when the dialog closes. */
    onRun: (action: TableAction, opener: HTMLElement, values?: Record<string, unknown>) => void;
}

/** The overflow menu of a row's actions. */
export default function ActionMenu({ items, label = t('action.more'), onRun }: ActionMenuProps) {
    const button = useRef<HTMLButtonElement>(null);

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    ref={button}
                    variant="ghost"
                    size="icon-sm"
                    aria-label={label}
                    className="text-muted-foreground"
                >
                    <Ellipsis />
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="min-w-44">
                {items.map(({ action, url, values }) => {
                    const content = (
                        <>
                            <ActionIcon name={action.icon} />
                            {action.label}
                        </>
                    );
                    const variant = action.color === 'red' ? 'destructive' : 'default';
                    return action.link && url ? (
                        <DropdownMenuItem key={action.name} asChild variant={variant}>
                            <Link href={url}>{content}</Link>
                        </DropdownMenuItem>
                    ) : (
                        <DropdownMenuItem
                            key={action.name}
                            variant={variant}
                            onSelect={() => {
                                if (button.current) onRun(action, button.current, values);
                            }}
                        >
                            {content}
                        </DropdownMenuItem>
                    );
                })}
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
