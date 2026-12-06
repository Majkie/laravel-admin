import { Link } from '@inertiajs/react';
import AuthForm from '../../../components/auth/AuthForm';
import AuthLayout from '../../../components/auth/AuthLayout';
import type { AuthPageProps } from '../../../components/auth/types';
import { ButtonLink } from '../../../components/Button';
import { t } from '@laravel-admin/core';

interface ResetPasswordProps extends AuthPageProps {
    expired: boolean;
    forgotUrl: string;
}

export default function ResetPassword({
    form,
    values,
    action,
    submitLabel,
    links,
    expired,
    forgotUrl,
}: ResetPasswordProps) {
    if (expired) {
        return (
            <AuthLayout
                title={t('auth.expired_title')}
                description={t('auth.expired_text')}
                footer={
                    <Link href={links.login} className="font-medium text-foreground underline-offset-4 hover:underline">
                        {t('auth.back_to_sign_in')}
                    </Link>
                }
            >
                <ButtonLink href={forgotUrl} className="w-full">
                    {t('auth.request_link')}
                </ButtonLink>
            </AuthLayout>
        );
    }

    return (
        <AuthLayout title={t('auth.choose_password')} description={t('auth.choose_password_text')}>
            <AuthForm form={form} values={values} action={action} submitLabel={submitLabel} />
        </AuthLayout>
    );
}
