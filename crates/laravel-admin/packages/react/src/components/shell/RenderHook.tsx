import { usePage } from '@inertiajs/react';
import type { AdminShared } from '@laravel-admin/core';
import { hooks } from '../../registries';

export default function RenderHook({ name }: { name: string }) {
    const { admin } = usePage<{ admin: AdminShared }>().props;
    const entries = admin.extensions?.hooks[name] ?? [];

    return (
        <>
            {entries.map((entry, index) => {
                if (!hooks.has(entry.component)) return null;
                const Component = hooks.get(entry.component);
                return <Component key={`${entry.component}-${index}`} slot={name} props={entry.props} />;
            })}
        </>
    );
}
