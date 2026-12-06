import type { AdminTheme } from '@laravel-admin/core';
import { cn } from '../../lib/utils';

export default function BrandMark({
    name,
    theme,
    className,
    imageClassName,
}: {
    name: string;
    theme?: AdminTheme;
    className?: string;
    imageClassName?: string;
}) {
    if (theme?.logo) {
        return (
            <>
                <img
                    src={theme.logo}
                    alt=""
                    aria-hidden
                    className={cn('shrink-0 object-contain', theme.logoDark && 'dark:hidden', imageClassName)}
                />
                {theme.logoDark && (
                    <img
                        src={theme.logoDark}
                        alt=""
                        aria-hidden
                        className={cn('hidden shrink-0 object-contain dark:block', imageClassName)}
                    />
                )}
            </>
        );
    }
    return (
        <span
            aria-hidden
            className={cn(
                'flex shrink-0 items-center justify-center rounded-md bg-brand font-semibold text-brand-foreground',
                className,
            )}
        >
            {name.charAt(0).toUpperCase()}
        </span>
    );
}
