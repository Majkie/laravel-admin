import { Link } from '@inertiajs/react';
import AuthForm from '../../../components/auth/AuthForm';
import AuthLayout from '../../../components/auth/AuthLayout';
import type { AuthPageProps } from '../../../components/auth/types';
import { t } from '@laravel-admin/core';

export default function ForgotPassword({ form, values, action, submitLabel, links }: AuthPageProps) {
    return (
        <AuthLayout
            title={t('auth.forgot_title')}
            description={t('auth.forgot_text')}
            footer={
                <Link href={links.login} className="font-medium text-foreground underline-offset-4 hover:underline">
                    {t('auth.back_to_sign_in')}
                </Link>
            }
        >
            <AuthForm form={form} values={values} action={action} submitLabel={submitLabel} />
        </AuthLayout>
    );
}
