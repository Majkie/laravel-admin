import { t, type IndexProps, type LiveEvent } from '@laravel-admin/core';
import { useCallback, useMemo } from 'react';
import { ButtonLink } from '../../../components/Button';
import DataTable from '../../../components/table/DataTable';
import { LiveDot } from '../../../components/live/presence';
import { useLiveMarks, useLiveReload } from '../../../components/live/useLive';
import PageHeader from '../../../components/shell/PageHeader';
import SubNavigation from '../../../components/shell/SubNavigation';
import { DeferredWidgets } from '../../../components/widgets/Widgets';

const LIVE_PROPS = ['table', 'widgets'];

export default function Index({ resource, table, widgets, live }: IndexProps) {
    const [marks, mark] = useLiveMarks();
    const channels = useMemo(() => Object.values(live?.channels ?? {}), [live?.channels]);
    const props = useCallback(() => LIVE_PROPS, []);
    const onEvent = useCallback(
        (event: LiveEvent) => {
            if (event.resource === resource.slug && event.key !== null && event.op !== 'deleted') mark(event.key);
        },
        [resource.slug, mark],
    );
    const connected = useLiveReload({ channels, props, onEvent });

    return (
        <>
            <PageHeader
                title={resource.pluralLabel}
                actions={
                    <>
                        <LiveDot connected={connected} />
                        {resource.createUrl && (
                            <ButtonLink href={resource.createUrl}>
                                {t('resource.new', { label: resource.label.toLowerCase(), Label: resource.label })}
                            </ButtonLink>
                        )}
                    </>
                }
            />
            <SubNavigation />
            <DeferredWidgets widgets={widgets} className="mb-6" />
            <DataTable
                table={table}
                only="table"
                reloadAfterAction={['table', 'widgets']}
                highlight={marks}
                empty={
                    <div className="flex flex-col items-center gap-3 px-6 py-14 text-center">
                        <p className="font-medium">
                            {t('resource.empty', { label: resource.pluralLabel.toLowerCase() })}
                        </p>
                        <p className="max-w-sm text-sm text-admin-text-muted">{t('table.empty_text')}</p>
                        {resource.createUrl && (
                            <ButtonLink href={resource.createUrl} variant="secondary">
                                {t('resource.new', { label: resource.label.toLowerCase(), Label: resource.label })}
                            </ButtonLink>
                        )}
                    </div>
                }
            />
        </>
    );
}
