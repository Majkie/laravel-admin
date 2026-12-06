import type { FormPageProps, TableData } from '@laravel-admin/core';
import ActionButton from '../../components/actions/ActionButton';
import useActionRunner from '../../components/actions/useActionRunner';
import PageHeader from '../../components/shell/PageHeader';
import SchemaForm from '../../components/form/SchemaForm';
import SubNavigation from '../../components/shell/SubNavigation';
import { t } from '@laravel-admin/core';

export default function FormPage({
    title,
    description,
    form,
    values,
    action,
    submitLabel,
    canSave,
    headerActions,
}: FormPageProps) {
    const runner = useActionRunner({ actionsUrl: headerActions.actionsUrl } as TableData, { only: ['values', 'form'] });

    return (
        <>
            <PageHeader
                title={title}
                description={description ?? undefined}
                actions={headerActions.actions.map((header) => (
                    <ActionButton
                        key={header.name}
                        action={header}
                        url={header.url}
                        onRun={(opener) => runner.request(header, [], opener)}
                    />
                ))}
            />
            <SubNavigation />
            {canSave ? (
                <SchemaForm form={form} values={values} action={action} submitLabel={submitLabel} />
            ) : (
                <p className="rounded-xl border border-dashed p-6 text-sm text-muted-foreground">
                    {t('form_page.read_only')}
                </p>
            )}
            {runner.dialog}
        </>
    );
}
