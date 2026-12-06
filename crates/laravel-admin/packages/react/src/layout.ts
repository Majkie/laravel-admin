import { usePage, type ResolvedComponent } from '@inertiajs/react';
import { setI18n, type I18nShared } from '@laravel-admin/core';
import type { ReactNode } from 'react';
import AdminLayout from './components/shell/AdminLayout';
import { pages } from './pages';

type PageLoader = () => Promise<unknown>;

function AuthLayoutShell({ children }: { children?: ReactNode }) {
    const { i18n } = usePage<{ i18n?: I18nShared }>().props;
    if (i18n) setI18n(i18n);
    return children;
}

/** Pass to createInertiaApp({ layout }). Every `admin/` page gets the admin shell. */
export function adminLayout(name: string) {
    if (!name.startsWith('admin/')) return undefined;
    return name.startsWith('admin/auth/') ? AuthLayoutShell : AdminLayout;
}

/** Host pages win over package pages of the same name. */
export async function resolveAdminPage(name: string, appPages: Record<string, PageLoader>) {
    const path = `./pages/${name}.tsx`;
    const loader = appPages[path] ?? pages[path];
    if (!loader) {
        throw new Error(`Page not found: ${name}`);
    }
    const module = (await loader()) as { default: ResolvedComponent };
    return module.default;
}
