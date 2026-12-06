import type { FormAction, FormSchema } from '@laravel-admin/core';
import PageHeader from '../../components/shell/PageHeader';
import SchemaForm from '../../components/form/SchemaForm';
import { t } from '@laravel-admin/core';

interface ProfileForm {
    form: FormSchema;
    values: Record<string, unknown>;
    action: FormAction;
}

interface ProfileProps {
    title: string;
    profile: ProfileForm;
    password: ProfileForm;
}

export default function Profile({ title, profile, password }: ProfileProps) {
    return (
        <>
            <PageHeader title={title} />
            <div className="flex max-w-3xl flex-col gap-10">
                <section aria-labelledby="profile-heading" className="flex flex-col gap-4">
                    <div>
                        <h2 id="profile-heading" className="text-base font-semibold">
                            {t('profile.information')}
                        </h2>
                        <p className="text-sm text-muted-foreground">{t('profile.information_help')}</p>
                    </div>
                    <SchemaForm form={profile.form} values={profile.values} action={profile.action} />
                </section>
                <section aria-labelledby="password-heading" className="flex flex-col gap-4">
                    <div>
                        <h2 id="password-heading" className="text-base font-semibold">
                            {t('profile.change_password')}
                        </h2>
                        <p className="text-sm text-muted-foreground">{t('profile.change_password_help')}</p>
                    </div>
                    <SchemaForm
                        form={password.form}
                        values={password.values}
                        action={password.action}
                        submitLabel={t('profile.update_password')}
                        resetOnSuccess
                    />
                </section>
            </div>
        </>
    );
}
