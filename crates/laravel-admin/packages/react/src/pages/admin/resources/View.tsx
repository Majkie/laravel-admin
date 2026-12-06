import type { LiveEvent, TableData, ViewProps } from '@laravel-admin/core';
import { touchesRecord } from '@laravel-admin/core';
import { useCallback, useMemo } from 'react';
import { ButtonLink } from '../../../components/Button';
import ActionButton from '../../../components/actions/ActionButton';
import useActionRunner from '../../../components/actions/useActionRunner';
import DataTable from '../../../components/table/DataTable';
import DeleteButton from '../../../components/actions/DeleteButton';
import Infolist from '../../../components/infolist/Infolist';
import { LiveDot, PresenceAvatars, PresenceProvider } from '../../../components/live/presence';
import { useLiveReload } from '../../../components/live/useLive';
import PageHeader from '../../../components/shell/PageHeader';
import SubNavigation from '../../../components/shell/SubNavigation';
import TrashedBanner from '../../../components/actions/TrashedBanner';
import { t } from '@laravel-admin/core';

const RECORD_PROPS = ['title', 'record', 'infolist', 'values', 'recordActions', 'relations', 'trashed'];

export default function View({
    resource,
    record,
    infolist,
    values,
    recordActions,
    relations,
    editUrl,
    deleteUrl,
    trashed,
    live,
}: ViewProps) {
    const label = resource.label.toLowerCase();
    const liveRecord = live?.record ?? null;
    const channels = useMemo(() => Object.values(live?.channels ?? {}), [live?.channels]);
    const props = useCallback(
        (event: LiveEvent | null) => {
            if (event === null || touchesRecord(event, liveRecord)) {
                return event?.op === 'deleted' ? [] : RECORD_PROPS;
            }
            return event.resource === resource.slug ? [] : ['relations'];
        },
        [liveRecord, resource.slug],
    );
    const connected = useLiveReload({ channels, props });
    const runner = useActionRunner({ actionsUrl: recordActions.actionsUrl } as TableData, {
        only: ['values', 'relations', 'recordActions'],
    });

    return (
        <PresenceProvider record={liveRecord}>
            <PageHeader
                title={record.title}
                actions={
                    <>
                        <PresenceAvatars />
                        <LiveDot connected={connected} />
                        {recordActions.row.actions.map(({ name, url, values: dialog }) => {
                            const action = recordActions.actions.find((candidate) => candidate.name === name);
                            return action ? (
                                <ActionButton
                                    key={name}
                                    action={action}
                                    url={url}
                                    onRun={(opener) => runner.request(action, [recordActions.row.key], opener, dialog)}
                                />
                            ) : null;
                        })}
                        {editUrl && <ButtonLink href={editUrl}>{t('common.edit')}</ButtonLink>}
                        {deleteUrl && <DeleteButton url={deleteUrl} label={label} />}
                    </>
                }
            />
            <SubNavigation />
            {trashed && <TrashedBanner trashed={trashed} label={label} />}
            <Infolist schema={infolist} values={values} />
            {runner.dialog}
            {relations.map((relation) => (
                <section key={relation.name} aria-labelledby={`relation-${relation.name}`} className="mt-10">
                    <h2 id={`relation-${relation.name}`} className="mb-3 text-base font-semibold">
                        {relation.label}
                    </h2>
                    <DataTable table={relation.table} only="relations" />
                </section>
            ))}
        </PresenceProvider>
    );
}
