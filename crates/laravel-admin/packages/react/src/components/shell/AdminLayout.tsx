import { usePage } from '@inertiajs/react';
import type { AdminShared, Breadcrumb, I18nShared, NavigationItem } from '@laravel-admin/core';
import { navigationGroups, t } from '@laravel-admin/core';
import type { ReactNode } from 'react';
import FlashToast from '../notifications/FlashToast';
import PanelAssets from './PanelAssets';
import RenderHook from './RenderHook';
import AssistantPanel, { AssistantTrigger } from '../assistant/Assistant';
import LiveNavigation from '../live/LiveNavigation';
import NotificationBell from '../notifications/NotificationBell';
import AppSidebar from './AppSidebar';
import Breadcrumbs from './Breadcrumbs';
import { ShellDirection, ShellHead, useShell } from './Shell';
import CommandPalette from './CommandPalette';
import { Separator } from '../ui/separator';
import { SidebarInset, SidebarProvider, SidebarTrigger } from '../ui/sidebar';

function activeTrail(items: NavigationItem[]): NavigationItem[] {
    for (const item of items) {
        const below = activeTrail(item.children ?? []);
        if (below.length > 0) return [item, ...below];
        if (item.active) return [item];
    }
    return [];
}

/** Pages without their own `breadcrumbs` prop get the trail of the active navigation item. */
function fallbackBreadcrumbs(admin: AdminShared): Breadcrumb[] {
    const trail = navigationGroups(admin.navigation).flatMap((group) => activeTrail(group.items));
    return trail.map((item, index) => ({ label: item.label, url: index === trail.length - 1 ? null : item.url }));
}

export default function AdminLayout({ children }: { children?: ReactNode }) {
    const { admin, breadcrumbs, i18n } = usePage<{
        admin: AdminShared;
        breadcrumbs?: Breadcrumb[];
        i18n?: I18nShared;
    }>().props;

    useShell(admin, i18n);

    return (
        <ShellDirection dir={admin.dir}>
            <SidebarProvider className="h-svh overflow-hidden font-sans text-foreground">
                <ShellHead theme={admin.theme} />
                <a
                    href="#admin-content"
                    className="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:start-2 focus:z-50 focus:rounded-md focus:bg-popover focus:px-3 focus:py-2 focus:text-sm focus:shadow-lg"
                >
                    {t('shell.skip_to_content')}
                </a>
                <AppSidebar admin={admin} />
                <SidebarInset className="min-w-0 overflow-hidden bg-background ring-border/70 md:ring-1">
                    <header className="flex h-13 shrink-0 items-center gap-2 border-b px-3 sm:px-4">
                        <SidebarTrigger className="-ms-1 text-muted-foreground" />
                        <Separator orientation="vertical" className="me-1 data-[orientation=vertical]:h-4" />
                        <Breadcrumbs items={breadcrumbs ?? fallbackBreadcrumbs(admin)} />
                        <div className="ms-auto flex items-center gap-1">
                            <CommandPalette admin={admin} />
                            <RenderHook name="topbar.end" />
                            {admin.notifications && <NotificationBell notifications={admin.notifications} />}
                            {admin.ai && <AssistantTrigger ai={admin.ai} />}
                        </div>
                    </header>
                    {/* The panel scrolls, not the document, so the frame around it stays put. */}
                    <div
                        id="admin-content"
                        tabIndex={-1}
                        scroll-region=""
                        className="min-h-0 flex-1 overflow-y-auto px-4 py-6 outline-none sm:px-6 lg:px-8 lg:py-8"
                    >
                        <div className="mx-auto max-w-7xl">{children}</div>
                    </div>
                </SidebarInset>
                {admin.ai && (
                    <AssistantPanel
                        ai={admin.ai}
                        scope={`${admin.id ?? admin.path}:${admin.tenant?.current?.slug ?? ''}`}
                    />
                )}
                {admin.live && admin.live.badges.length > 0 && <LiveNavigation live={admin.live} />}
                <FlashToast />
                {admin.extensions && (
                    <PanelAssets scripts={admin.extensions.assets.scripts} styles={admin.extensions.assets.styles} />
                )}
            </SidebarProvider>
        </ShellDirection>
    );
}
