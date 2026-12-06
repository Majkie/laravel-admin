import { usePage } from '@inertiajs/react';
import type { AccessTokensProps } from '@laravel-admin/core';
import { useEffect, useState } from 'react';
import RevealedToken, { type IssuedToken } from '../../components/access/RevealedToken';
import Button from '../../components/Button';
import DataTable from '../../components/table/DataTable';
import PageHeader from '../../components/shell/PageHeader';
import SchemaForm from '../../components/form/SchemaForm';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '../../components/ui/dialog';
import { t } from '@laravel-admin/core';

export default function AccessTokens({ title, table, form, values, action }: AccessTokensProps) {
    const { flash } = usePage();
    const issued = flash.accessToken as IssuedToken | undefined;
    const [creating, setCreating] = useState(false);
    const [revealed, setRevealed] = useState<IssuedToken | null>(null);

    useEffect(() => {
        if (issued) {
            setCreating(false);
            setRevealed(issued);
        }
    }, [issued]);

    return (
        <>
            <PageHeader
                title={title}
                description={t('tokens.description')}
                actions={<Button onClick={() => setCreating(true)}>{t('tokens.new')}</Button>}
            />
            <DataTable
                table={table}
                only="table"
                empty={
                    <div className="flex flex-col items-center gap-3 px-6 py-14 text-center">
                        <p className="font-medium">{t('tokens.empty_title')}</p>
                        <p className="max-w-sm text-sm text-admin-text-muted">{t('tokens.empty_text')}</p>
                        <Button variant="secondary" onClick={() => setCreating(true)}>
                            {t('tokens.new')}
                        </Button>
                    </div>
                }
            />
            <Dialog open={creating} onOpenChange={setCreating}>
                <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-xl">
                    <DialogHeader>
                        <DialogTitle>{t('tokens.dialog_title')}</DialogTitle>
                        <DialogDescription>{t('tokens.dialog_text')}</DialogDescription>
                    </DialogHeader>
                    <SchemaForm form={form} values={values} action={action} submitLabel={t('tokens.create')} />
                </DialogContent>
            </Dialog>
            <RevealedToken token={revealed} onClose={() => setRevealed(null)} />
        </>
    );
}
