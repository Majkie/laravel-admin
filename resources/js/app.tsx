import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import { adminLayout, resolveAdminPage } from '@laravel-admin/react/layout';
import './plugins/system';

void createInertiaApp({
    serverHead: true,
    progress: {
        color: '#F53003',
    },
    layout: adminLayout,
    resolve: (name) => resolveAdminPage(name, import.meta.glob('./pages/**/*.tsx')),
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
