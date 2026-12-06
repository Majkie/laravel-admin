import { Link, usePage } from '@inertiajs/react';
import type { NavigationItem, PageChrome } from '@laravel-admin/core';
import { Icon } from '../../icons';
import { cn } from '../../lib/utils';
import { t } from '@laravel-admin/core';

interface SubNavigationProps {
    /** Defaults to the page's `subNavigation` prop. */
    items?: NavigationItem[];
}

/** Tabs between the pages of one record. Renders nothing when there is only one page to show. */
export default function SubNavigation({ items }: SubNavigationProps) {
    const { subNavigation } = usePage<PageChrome & Record<string, unknown>>().props;
    const tabs = items ?? subNavigation ?? [];
    if (tabs.length < 2) return null;

    return (
        <nav aria-label={t('shell.sections')} className="-mt-2 mb-6 flex gap-1 overflow-x-auto border-b">
            {tabs.map((tab) => (
                <Link
                    key={tab.url}
                    href={tab.url}
                    aria-current={tab.active ? 'page' : undefined}
                    className={cn(
                        '-mb-px inline-flex items-center gap-1.5 border-b-2 px-3 py-2 text-sm font-medium whitespace-nowrap transition-colors',
                        tab.active
                            ? 'border-foreground text-foreground'
                            : 'border-transparent text-muted-foreground hover:text-foreground',
                    )}
                >
                    <Icon name={tab.icon} className="size-4" />
                    {tab.label}
                </Link>
            ))}
        </nav>
    );
}
