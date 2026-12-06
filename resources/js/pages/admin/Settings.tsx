import type { AdminShared } from '@laravel-admin/react';
import { PageHeader } from '@laravel-admin/react';

interface Props {
    admin: AdminShared;
    title: string;
    heading: string;
    description: string;
}

export default function Settings({ title, description }: Props) {
    return (
        <>
            <PageHeader title={title} description={description} />
            <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">
                Nothing to configure yet.
            </div>
        </>
    );
}
