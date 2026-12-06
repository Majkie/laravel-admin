import type { AdminShared } from '@laravel-admin/react';
import { PageHeader } from '@laravel-admin/react';

interface Props {
    admin: AdminShared;
    title: string;
    totalPosts: number;
}

export default function Reports({ title, totalPosts }: Props) {
    return (
        <>
            <PageHeader title={title} />
            <div className="rounded-xl border border-admin-border bg-admin-surface p-5 shadow-admin">
                <p className="text-sm text-admin-text-muted">Total posts</p>
                <p className="text-3xl font-semibold tracking-tight tabular-nums">
                    {totalPosts.toLocaleString('en-US')}
                </p>
            </div>
        </>
    );
}
