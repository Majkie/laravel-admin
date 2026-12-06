import { Link } from '@inertiajs/react';
import AuthForm from '../../../components/auth/AuthForm';
import AuthLayout from '../../../components/auth/AuthLayout';
import type { AuthPageProps } from '../../../components/auth/types';
import { t } from '@laravel-admin/core';

export default function Register({ form, values, action, submitLabel, links }: AuthPageProps) {
    return (
        <AuthLayout
            title={t('auth.create_account')}
            footer={
                <>
                    {t('auth.have_account')}{' '}
                    <Link href={links.login} className="font-medium text-foreground underline-offset-4 hover:underline">
                        {t('auth.sign_in')}
                    </Link>
                </>
            }
        >
            <AuthForm form={form} values={values} action={action} submitLabel={submitLabel} />
        </AuthLayout>
    );
}
