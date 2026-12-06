import { Link } from '@inertiajs/react';
import type { Breadcrumb as Crumb } from '@laravel-admin/core';
import { Fragment } from 'react';
import {
    Breadcrumb,
    BreadcrumbItem,
    BreadcrumbLink,
    BreadcrumbList,
    BreadcrumbPage,
    BreadcrumbSeparator,
} from '../ui/breadcrumb';

export default function Breadcrumbs({ items }: { items: Crumb[] }) {
    if (items.length === 0) return null;
    return (
        <Breadcrumb className="min-w-0">
            <BreadcrumbList className="flex-nowrap">
                {items.map((item, index) => {
                    const last = index === items.length - 1;
                    return (
                        <Fragment key={`${index}-${item.label}`}>
                            {/* On small screens only the current page fits. */}
                            <BreadcrumbItem className={last ? 'min-w-0' : 'hidden md:inline-flex'}>
                                {item.url && !last ? (
                                    <BreadcrumbLink asChild>
                                        <Link href={item.url}>{item.label}</Link>
                                    </BreadcrumbLink>
                                ) : (
                                    <BreadcrumbPage className="truncate">{item.label}</BreadcrumbPage>
                                )}
                            </BreadcrumbItem>
                            {!last && <BreadcrumbSeparator className="hidden md:list-item" />}
                        </Fragment>
                    );
                })}
            </BreadcrumbList>
        </Breadcrumb>
    );
}
