import type { CreateProps } from '@laravel-admin/core';
import SchemaForm from '../../../components/form/SchemaForm';
import PageHeader from '../../../components/shell/PageHeader';
import SubNavigation from '../../../components/shell/SubNavigation';
import { t } from '@laravel-admin/core';
import { useMemo } from 'react';

export default function Create({ resource, form, values, action }: CreateProps) {
    const subject = useMemo(() => ({ resource: resource.slug, key: null }), [resource.slug]);

    return (
        <>
            <PageHeader title={t('resource.new', { label: resource.label.toLowerCase(), Label: resource.label })} />
            <SubNavigation />
            <SchemaForm
                form={form}
                values={values}
                subject={subject}
                action={action}
                submitLabel={t('resource.create', { label: resource.label.toLowerCase(), Label: resource.label })}
                cancelUrl={resource.indexUrl}
            />
        </>
    );
}
