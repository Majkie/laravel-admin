import type { ActivityProps } from '@laravel-admin/core';
import DataTable from '../../components/table/DataTable';
import PageHeader from '../../components/shell/PageHeader';
import { t } from '@laravel-admin/core';

export default function Activity({ title, table }: ActivityProps) {
    return (
        <>
            <PageHeader title={title} description={t('activity.description')} />
            <DataTable
                table={table}
                only="table"
                empty={
                    <div className="flex flex-col items-center gap-3 px-6 py-14 text-center">
                        <p className="font-medium">{t('activity.empty_title')}</p>
                        <p className="max-w-sm text-sm text-admin-text-muted">{t('activity.empty_text')}</p>
                    </div>
                }
            />
        </>
    );
}
