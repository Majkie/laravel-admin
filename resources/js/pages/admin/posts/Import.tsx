import type { ResourcePageProps } from '@laravel-admin/react';
import { PageHeader } from '@laravel-admin/react';

interface Props extends ResourcePageProps {
    statuses: [string, string][];
}

export default function Import({ resource, statuses }: Props) {
    return (
        <>
            <PageHeader
                title={`Import ${resource.pluralLabel.toLowerCase()}`}
                description="Bring posts in from a CSV export."
            />
            <div className="rounded-xl border bg-card p-5 text-card-foreground">
                <p className="text-sm text-muted-foreground">Imported posts start as</p>
                <ul className="mt-2 flex gap-2 text-sm">
                    {statuses.map(([value, label]) => (
                        <li key={value} className="rounded-md border px-2 py-1">
                            {label}
                        </li>
                    ))}
                </ul>
            </div>
        </>
    );
}
