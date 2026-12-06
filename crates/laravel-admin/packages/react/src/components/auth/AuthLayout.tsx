import { usePage } from '@inertiajs/react';
import type { AdminLocale, AdminTheme, Direction, I18nShared } from '@laravel-admin/core';
import type { ReactNode } from 'react';
import FlashToast from '../notifications/FlashToast';
import BrandMark from '../shell/BrandMark';
import { LocaleSelect } from '../shell/LocaleSwitcher';
import { ShellDirection, ShellHead, useShell } from '../shell/Shell';
import { Card, CardContent, CardDescription, CardHeader } from '../ui/card';

export interface AuthPanel {
    name: string;
    path: string;
    locale?: string;
    dir?: Direction;
    locales?: AdminLocale[];
    localeUrl?: string;
    theme?: AdminTheme;
}

interface AuthLayoutProps {
    title: string;
    description?: string;
    children: ReactNode;
    footer?: ReactNode;
}

export default function AuthLayout({ title, description, children, footer }: AuthLayoutProps) {
    const { panel, i18n } = usePage<{ panel: AuthPanel; i18n?: I18nShared }>().props;

    useShell(panel, i18n);

    return (
        <ShellDirection dir={panel.dir}>
            <ShellHead theme={panel.theme} />
            <div className="bg-background">
                <div className="flex min-h-svh flex-col items-center justify-center gap-6 bg-muted/40 px-4 py-10 font-sans text-foreground">
                    <div className="flex items-center gap-2.5">
                        <BrandMark
                            name={panel.name}
                            theme={panel.theme}
                            className="size-9 text-base"
                            imageClassName="size-9"
                        />
                        <span className="text-lg font-semibold tracking-tight">{panel.name}</span>
                    </div>
                    <main className="w-full max-w-sm">
                        <Card className="gap-5">
                            <CardHeader className="text-center">
                                <h1 className="text-xl leading-none font-semibold">{title}</h1>
                                {description && <CardDescription>{description}</CardDescription>}
                            </CardHeader>
                            <CardContent className="flex flex-col gap-5">{children}</CardContent>
                        </Card>
                        {footer && <div className="mt-5 text-center text-sm text-muted-foreground">{footer}</div>}
                    </main>
                    <LocaleSelect locales={panel.locales} localeUrl={panel.localeUrl} />
                    <FlashToast />
                </div>
            </div>
        </ShellDirection>
    );
}
