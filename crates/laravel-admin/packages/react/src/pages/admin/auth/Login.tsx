import { Link } from '@inertiajs/react';
import AuthForm from '../../../components/auth/AuthForm';
import AuthLayout from '../../../components/auth/AuthLayout';
import type { AuthPageProps } from '../../../components/auth/types';
import { t } from '@laravel-admin/core';

export default function Login({ form, values, action, submitLabel, links }: AuthPageProps) {
    return (
        <AuthLayout
            title={t('auth.sign_in')}
            description={t('auth.sign_in_text')}
            footer={
                links.register && (
                    <>
                        {t('auth.no_account')}{' '}
                        <Link
                            href={links.register}
                            className="font-medium text-foreground underline-offset-4 hover:underline"
                        >
                            {t('auth.create_one')}
                        </Link>
                    </>
                )
            }
        >
            <AuthForm form={form} values={values} action={action} submitLabel={submitLabel} />
            {links.forgotPassword && (
                <Link
                    href={links.forgotPassword}
                    className="-mt-1 self-center text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
                >
                    {t('auth.forgot')}
                </Link>
            )}
        </AuthLayout>
    );
}
