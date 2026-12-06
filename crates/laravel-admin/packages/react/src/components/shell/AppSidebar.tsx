import { Link, router } from '@inertiajs/react';
import type { AdminShared, NavigationItem } from '@laravel-admin/core';
import { navigationGroups, t } from '@laravel-admin/core';
import { ChevronRight, ChevronsUpDown, LogOut, Monitor, Moon, Sun, UserRound } from 'lucide-react';
import { useEffect, type ReactNode } from 'react';
import { Icon } from '../../icons';
import TenantSwitcher from './TenantSwitcher';
import { canSwitchTheme, useTheme, type Theme } from '../../theme';
import BrandMark from './BrandMark';
import RenderHook from './RenderHook';
import { LocaleItems, hasLocaleChoice } from './LocaleSwitcher';
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '../ui/collapsible';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '../ui/dropdown-menu';
import {
    Sidebar,
    SidebarContent,
    SidebarFooter,
    SidebarGroup,
    SidebarGroupLabel,
    SidebarHeader,
    SidebarMenu,
    SidebarMenuBadge,
    SidebarMenuButton,
    SidebarMenuItem,
    SidebarMenuSub,
    SidebarMenuSubButton,
    SidebarMenuSubItem,
    SidebarRail,
    useSidebar,
} from '../ui/sidebar';

function hasActive(item: NavigationItem): boolean {
    return item.active || (item.children ?? []).some(hasActive);
}

/** An Inertia link inside the panel, a plain anchor for another site. Extra props come from `asChild` parents. */
function NavLink({ item, children, ...props }: { item: NavigationItem; children: ReactNode; className?: string }) {
    if (/^https?:\/\//.test(item.url)) {
        return (
            <a href={item.url} target="_blank" rel="noreferrer" {...props}>
                {children}
            </a>
        );
    }
    return (
        <Link href={item.url} aria-current={item.active ? 'page' : undefined} {...props}>
            {children}
        </Link>
    );
}

function ItemContent({ item }: { item: NavigationItem }) {
    return (
        <>
            <Icon name={item.icon} className={item.active ? 'text-brand' : 'text-muted-foreground'} />
            <span>{item.label}</span>
        </>
    );
}

function NavItem({ item }: { item: NavigationItem }) {
    const children = item.children ?? [];

    if (children.length === 0) {
        return (
            <SidebarMenuItem>
                <SidebarMenuButton asChild isActive={item.active} tooltip={item.label}>
                    <NavLink item={item}>
                        <ItemContent item={item} />
                    </NavLink>
                </SidebarMenuButton>
                {item.badge && <SidebarMenuBadge className="tabular-nums">{item.badge}</SidebarMenuBadge>}
            </SidebarMenuItem>
        );
    }

    return (
        <Collapsible asChild defaultOpen={hasActive(item)} className="group/collapsible">
            <SidebarMenuItem>
                <CollapsibleTrigger asChild>
                    <SidebarMenuButton isActive={item.active} tooltip={item.label}>
                        <ItemContent item={item} />
                        <ChevronRight className="ms-auto transition-transform duration-200 group-data-[state=open]/collapsible:rotate-90 rtl:rotate-180 rtl:group-data-[state=open]/collapsible:rotate-90 motion-reduce:transition-none" />
                    </SidebarMenuButton>
                </CollapsibleTrigger>
                <CollapsibleContent>
                    <SidebarMenuSub>
                        {children.map((child) => (
                            <SidebarMenuSubItem key={child.url}>
                                <SidebarMenuSubButton asChild isActive={child.active}>
                                    <NavLink item={child}>
                                        <span>{child.label}</span>
                                    </NavLink>
                                </SidebarMenuSubButton>
                            </SidebarMenuSubItem>
                        ))}
                    </SidebarMenuSub>
                </CollapsibleContent>
            </SidebarMenuItem>
        </Collapsible>
    );
}

function initials(name: string) {
    return name
        .split(/\s+/)
        .slice(0, 2)
        .map((part) => part.charAt(0).toUpperCase())
        .join('');
}

function ThemeItems() {
    const [theme, setTheme] = useTheme();
    if (!canSwitchTheme()) return null;
    return (
        <>
            <DropdownMenuLabel className="text-xs font-normal text-muted-foreground">
                {t('shell.appearance')}
            </DropdownMenuLabel>
            <DropdownMenuRadioGroup value={theme} onValueChange={(value) => setTheme(value as Theme)}>
                <DropdownMenuRadioItem value="light">
                    <Sun /> {t('shell.light')}
                </DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="dark">
                    <Moon /> {t('shell.dark')}
                </DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="system">
                    <Monitor /> {t('shell.system')}
                </DropdownMenuRadioItem>
            </DropdownMenuRadioGroup>
        </>
    );
}

function Footer({ admin }: { admin: AdminShared }) {
    const user = admin.user;
    const logoutUrl = user?.logoutUrl;
    const profileUrl = user?.profileUrl;

    return (
        <SidebarMenu>
            <SidebarMenuItem>
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <SidebarMenuButton
                            size={user ? 'lg' : 'default'}
                            tooltip={user ? user.name : t('shell.appearance')}
                        >
                            {user ? (
                                <>
                                    <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-sidebar-accent text-xs font-semibold">
                                        {initials(user.name)}
                                    </span>
                                    <span className="grid flex-1 text-start leading-tight">
                                        <span className="truncate font-medium">{user.name}</span>
                                        {user.email && (
                                            <span className="truncate text-xs text-muted-foreground">{user.email}</span>
                                        )}
                                    </span>
                                    <ChevronsUpDown className="ms-auto text-muted-foreground" />
                                </>
                            ) : (
                                <>
                                    <Sun className="text-muted-foreground dark:hidden" />
                                    <Moon className="hidden text-muted-foreground dark:block" />
                                    <span>{t('shell.appearance')}</span>
                                </>
                            )}
                        </SidebarMenuButton>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent side="top" align="start" className="min-w-52">
                        <ThemeItems />
                        {canSwitchTheme() && hasLocaleChoice(admin) && <DropdownMenuSeparator />}
                        <LocaleItems locales={admin.locales} localeUrl={admin.localeUrl} />
                        {profileUrl && (
                            <>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem asChild>
                                    <Link href={profileUrl}>
                                        <UserRound /> {t('shell.profile')}
                                    </Link>
                                </DropdownMenuItem>
                            </>
                        )}
                        {logoutUrl && (
                            <>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem onSelect={() => router.post(logoutUrl)}>
                                    <LogOut /> {t('shell.sign_out')}
                                </DropdownMenuItem>
                            </>
                        )}
                    </DropdownMenuContent>
                </DropdownMenu>
            </SidebarMenuItem>
        </SidebarMenu>
    );
}

export default function AppSidebar({ admin }: { admin: AdminShared }) {
    const { setOpenMobile } = useSidebar();
    useEffect(() => router.on('navigate', () => setOpenMobile(false)), [setOpenMobile]);

    return (
        <Sidebar variant="inset" collapsible="icon">
            <SidebarHeader>
                {admin.tenant ? (
                    <TenantSwitcher admin={admin} tenant={admin.tenant} />
                ) : (
                    <SidebarMenu>
                        <SidebarMenuItem>
                            <SidebarMenuButton size="lg" asChild tooltip={admin.name}>
                                <Link href={admin.path}>
                                    <BrandMark
                                        name={admin.name}
                                        theme={admin.theme}
                                        className="size-8 text-sm"
                                        imageClassName="size-8"
                                    />
                                    <span className="truncate font-semibold tracking-tight">{admin.name}</span>
                                </Link>
                            </SidebarMenuButton>
                        </SidebarMenuItem>
                    </SidebarMenu>
                )}
            </SidebarHeader>
            <SidebarContent>
                <nav aria-label={t('shell.main_navigation')} className="contents">
                    {navigationGroups(admin.navigation).map((group, index) => (
                        <SidebarGroup key={group.label ?? index}>
                            {group.label && <SidebarGroupLabel>{group.label}</SidebarGroupLabel>}
                            <SidebarMenu>
                                {group.items.map((item) => (
                                    <NavItem key={item.url} item={item} />
                                ))}
                            </SidebarMenu>
                        </SidebarGroup>
                    ))}
                </nav>
            </SidebarContent>
            <SidebarFooter>
                <RenderHook name="sidebar.footer" />
                <Footer admin={admin} />
            </SidebarFooter>
            <SidebarRail />
        </Sidebar>
    );
}
