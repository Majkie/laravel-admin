import type { LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';
import { cn } from '../../../lib/utils';

export interface ToolbarButton {
    name: string;
    label: string;
    icon: LucideIcon;
    active?: boolean;
    disabled?: boolean;
    onPress: () => void;
}

export function toolbarNames(value: unknown, available: readonly string[]): string[] {
    if (!Array.isArray(value)) return [...available];
    return (value as string[]).filter((name) => available.includes(name));
}

export function Toolbar({
    label,
    buttons,
    children,
}: {
    label: string;
    buttons: ToolbarButton[];
    children?: ReactNode;
}) {
    if (buttons.length === 0 && !children) return null;

    return (
        <div role="toolbar" aria-label={label} className="flex flex-wrap items-center gap-0.5 border-b bg-muted/40 p-1">
            {buttons.map(({ name, label: text, icon: Icon, active, disabled, onPress }) => (
                <button
                    key={name}
                    type="button"
                    title={text}
                    aria-label={text}
                    aria-pressed={active === undefined ? undefined : active}
                    disabled={disabled}
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={onPress}
                    className={cn(
                        'inline-flex size-8 items-center justify-center rounded-md text-muted-foreground transition-colors outline-none',
                        'hover:bg-accent hover:text-accent-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-40',
                        active && 'bg-accent text-accent-foreground',
                    )}
                >
                    <Icon className="size-4" aria-hidden />
                </button>
            ))}
            {children}
        </div>
    );
}

export const proseClasses = cn(
    'text-sm leading-relaxed',
    '[&_p]:my-2 [&_h1]:mt-4 [&_h1]:mb-2 [&_h1]:text-2xl [&_h1]:font-semibold [&_h2]:mt-4 [&_h2]:mb-2 [&_h2]:text-xl [&_h2]:font-semibold [&_h3]:mt-3 [&_h3]:mb-1.5 [&_h3]:text-lg [&_h3]:font-semibold',
    '[&_ul]:my-2 [&_ul]:list-disc [&_ul]:ps-6 [&_ol]:my-2 [&_ol]:list-decimal [&_ol]:ps-6 [&_li]:my-0.5',
    '[&_blockquote]:my-2 [&_blockquote]:border-s-4 [&_blockquote]:ps-3 [&_blockquote]:text-muted-foreground [&_hr]:my-4',
    '[&_a]:text-primary [&_a]:underline [&_a]:underline-offset-2',
    '[&_code]:rounded [&_code]:bg-muted [&_code]:px-1 [&_code]:py-0.5 [&_code]:font-mono [&_code]:text-[0.85em]',
    '[&_pre]:my-2 [&_pre]:overflow-x-auto [&_pre]:rounded-md [&_pre]:bg-muted [&_pre]:p-3 [&_pre_code]:bg-transparent [&_pre_code]:p-0',
);
