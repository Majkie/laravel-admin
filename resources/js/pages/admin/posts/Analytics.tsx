import type { ResourcePageProps } from '@laravel-admin/react';
import { PageHeader, SubNavigation } from '@laravel-admin/react';

interface Props extends ResourcePageProps {
    words: number;
    readingMinutes: number;
    status: string;
    featured: boolean;
}

function Stat({ label, value }: { label: string; value: string }) {
    return (
        <div className="rounded-xl border bg-card p-5 text-card-foreground">
            <p className="text-sm text-muted-foreground">{label}</p>
            <p className="text-3xl font-semibold tracking-tight tabular-nums">{value}</p>
        </div>
    );
}

export default function Analytics({ record, words, readingMinutes, status, featured }: Props) {
    return (
        <>
            <PageHeader title={record?.title ?? 'Analytics'} description="How the post reads and where it stands." />
            <SubNavigation />
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
                <Stat label="Words" value={words.toLocaleString('en-US')} />
                <Stat label="Reading time" value={`${readingMinutes} min`} />
                <Stat label="Status" value={status} />
                <Stat label="Featured" value={featured ? 'Yes' : 'No'} />
            </div>
        </>
    );
}
