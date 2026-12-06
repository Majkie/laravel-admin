import type { EditProps, LiveEvent } from '@laravel-admin/core';
import { t, touchesRecord } from '@laravel-admin/core';
import { useCallback, useMemo, useState } from 'react';
import { ButtonLink } from '../../../components/Button';
import DataTable from '../../../components/table/DataTable';
import DeleteButton from '../../../components/actions/DeleteButton';
import { LiveDot, PresenceAvatars, PresenceProvider } from '../../../components/live/presence';
import { useLiveReload } from '../../../components/live/useLive';
import PageHeader from '../../../components/shell/PageHeader';
import SchemaForm from '../../../components/form/SchemaForm';
import SubNavigation from '../../../components/shell/SubNavigation';
import TrashedBanner from '../../../components/actions/TrashedBanner';

function recordKey(url: string): string {
    return decodeURIComponent(url.split(/[?#]/)[0].split('/').pop() ?? '');
}

export default function Edit({
    resource,
    form,
    values,
    version,
    action,
    deleteUrl,
    relations,
    trashed,
    live,
}: EditProps) {
    const label = resource.label.toLowerCase();
    const record = live?.record ?? null;
    const [gone, setGone] = useState(false);
    const subject = useMemo(
        () => ({ resource: resource.slug, key: record?.key ?? recordKey(action.url) }),
        [resource.slug, record?.key, action.url],
    );
    const channels = useMemo(() => Object.values(live?.channels ?? {}), [live?.channels]);
    const props = useCallback(
        (event: LiveEvent | null) => {
            if (event === null) return ['values', 'version', 'relations'];
            if (!touchesRecord(event, record)) return event.resource === resource.slug ? [] : ['relations'];
            return event.op === 'deleted' ? [] : ['values', 'version'];
        },
        [record, resource.slug],
    );
    const onEvent = useCallback(
        (event: LiveEvent) => {
            if (event.op === 'deleted' && event.key !== null && touchesRecord(event, record)) setGone(true);
        },
        [record],
    );
    const connected = useLiveReload({ channels, props, onEvent });

    return (
        <PresenceProvider record={record}>
            <PageHeader
                title={t('resource.edit', { label, Label: resource.label })}
                actions={
                    <>
                        <PresenceAvatars />
                        <LiveDot connected={connected} />
                    </>
                }
            />
            <SubNavigation />
            {trashed && <TrashedBanner trashed={trashed} label={label} />}
            <SchemaForm
                form={form}
                values={values}
                version={version}
                subject={subject}
                gone={gone}
                action={action}
                submitLabel={t('resource.save_changes')}
                cancelUrl={resource.indexUrl}
                extra={deleteUrl ? <DeleteButton url={deleteUrl} label={label} /> : undefined}
            />
            {relations.map((relation) => (
                <section key={relation.name} aria-labelledby={`relation-${relation.name}`} className="mt-10">
                    <div className="mb-3 flex items-center justify-between gap-3">
                        <h2 id={`relation-${relation.name}`} className="text-base font-semibold">
                            {relation.label}
                        </h2>
                        {relation.createUrl && (
                            <ButtonLink href={relation.createUrl} variant="secondary">
                                {t('common.new')}
                            </ButtonLink>
                        )}
                    </div>
                    <DataTable table={relation.table} only="relations" />
                </section>
            ))}
        </PresenceProvider>
    );
}
