import { Link } from '@inertiajs/react';
import type { TableRows } from '@laravel-admin/core';
import { decodeEntities, formatNumber, isCursorPaginator, pageLinks, t } from '@laravel-admin/core';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import type { ReactNode } from 'react';
import { cn } from '../../lib/utils';
import { buttonVariants } from '../ui/button';

interface PaginationProps {
    paginator: TableRows;
    /** Inertia prop(s) that hold the paginated data; the links reload only these and keep the page's state. */
    only?: string | string[];
}

type Visit = { only?: string[]; preserveScroll?: boolean; preserveState?: boolean };

function Step({ url, visit, children }: { url: string | null; visit: Visit; children: ReactNode }) {
    const classes = cn(buttonVariants({ variant: 'outline', size: 'sm' }), 'gap-1 px-2.5');
    return url ? (
        <Link href={url} {...visit} className={classes}>
            {children}
        </Link>
    ) : (
        <span className={cn(classes, 'pointer-events-none opacity-50')} aria-disabled>
            {children}
        </span>
    );
}

const Previous = () => (
    <>
        <ChevronLeft className="rtl:rotate-180" /> {t('table.previous')}
    </>
);
const Next = () => (
    <>
        {t('table.next')} <ChevronRight className="rtl:rotate-180" />
    </>
);

export default function Pagination({ paginator, only }: PaginationProps) {
    const visit: Visit = only ? { only: [only].flat(), preserveScroll: true, preserveState: true } : {};
    const bar = 'flex flex-wrap items-center justify-between gap-3 border-t px-4 py-3 text-sm text-muted-foreground';

    if (isCursorPaginator(paginator)) {
        if (!paginator.prevUrl && !paginator.nextUrl) return null;
        return (
            <div className={cn(bar, 'justify-end')}>
                <nav aria-label={t('table.pagination')} className="flex items-center gap-2">
                    <Step url={paginator.prevUrl} visit={visit}>
                        <Previous />
                    </Step>
                    <Step url={paginator.nextUrl} visit={visit}>
                        <Next />
                    </Step>
                </nav>
            </div>
        );
    }

    if (paginator.total === 0) return null;

    return (
        <div className={bar}>
            <p className="tabular-nums">
                {t('table.showing', {
                    from: formatNumber(paginator.from ?? 0),
                    to: formatNumber(paginator.to ?? 0),
                    total: formatNumber(paginator.total),
                })}
            </p>
            {paginator.last_page > 1 && (
                <nav aria-label={t('table.pagination')} className="flex items-center gap-1">
                    <Step url={paginator.prev_page_url} visit={visit}>
                        <Previous />
                    </Step>
                    <div className="hidden items-center gap-1 sm:flex">
                        {pageLinks(paginator.links).map((link, index) => {
                            const label = decodeEntities(link.label);
                            const item = cn(
                                buttonVariants({ variant: link.active ? 'secondary' : 'ghost', size: 'sm' }),
                                'min-w-8 px-2 tabular-nums',
                            );
                            return link.url ? (
                                <Link
                                    key={`${label}-${index}`}
                                    href={link.url}
                                    {...visit}
                                    aria-current={link.active ? 'page' : undefined}
                                    aria-label={t('table.page', { page: label })}
                                    className={cn(item, link.active && 'font-semibold text-foreground')}
                                >
                                    {label}
                                </Link>
                            ) : (
                                <span key={`${label}-${index}`} className="px-1" aria-hidden={label === '...'}>
                                    {label === '...' ? '…' : label}
                                </span>
                            );
                        })}
                    </div>
                    <Step url={paginator.next_page_url} visit={visit}>
                        <Next />
                    </Step>
                </nav>
            )}
        </div>
    );
}
