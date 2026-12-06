import { PageHeader } from '@laravel-admin/react';

interface Props {
    title: string;
    system: { package: string; version: string; environment: string };
}

export default function SystemInfo({ title, system }: Props) {
    return (
        <>
            <PageHeader title={title} />
            <dl className="grid max-w-md grid-cols-2 gap-2 rounded-xl border bg-card p-5 text-sm">
                {Object.entries(system).map(([key, value]) => (
                    <div key={key} className="contents">
                        <dt className="text-muted-foreground capitalize">{key}</dt>
                        <dd className="font-medium">{value}</dd>
                    </div>
                ))}
            </dl>
        </>
    );
}
