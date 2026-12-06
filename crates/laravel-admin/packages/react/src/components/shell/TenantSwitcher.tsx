import { Link } from '@inertiajs/react';
import type { AdminShared, AdminTenantSummary } from '@laravel-admin/core';
import { Check, ChevronsUpDown, Plus, Settings } from 'lucide-react';
import type { ComponentProps, ReactNode } from 'react';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '../ui/dropdown-menu';
import { SidebarMenu, SidebarMenuButton, SidebarMenuItem, useSidebar } from '../ui/sidebar';
import { activeDirection, t } from '@laravel-admin/core';

function isExternal(href: string) {
    return /^https?:\/\//.test(href) && new URL(href).origin !== window.location.origin;
}

function TenantLink({ href, children, ...props }: ComponentProps<typeof Link> & { href: string; children: ReactNode }) {
    return isExternal(href) ? (
        <a href={href} {...(props as ComponentProps<'a'>)}>
            {children}
        </a>
    ) : (
        <Link href={href} {...props}>
            {children}
        </Link>
    );
}

function Avatar({ tenant, fallback }: { tenant: AdminTenantSummary | null; fallback: string }) {
    const name = tenant?.name ?? fallback;
    return (
        <span
            aria-hidden
            className="flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-md bg-brand text-sm font-semibold text-brand-foreground"
        >
            {tenant?.avatar ? (
                <img src={tenant.avatar} alt="" className="size-full object-cover" />
            ) : (
                name.charAt(0).toUpperCase()
            )}
        </span>
    );
}

/**
 * The sidebar header of a panel with tenants: the current tenant, and a menu to switch to another, open the
 * tenant's settings, or register a new one. Switching is a plain visit to the other tenant's dashboard.
 */
export default function TenantSwitcher({
    admin,
    tenant,
}: {
    admin: AdminShared;
    tenant: NonNullable<AdminShared['tenant']>;
}) {
    const { isMobile } = useSidebar();
    const { current, tenants, registrationUrl, profileUrl } = tenant;
    const others = tenants.filter((other) => other.slug !== current?.slug);
    const hasMenu = tenants.length > 1 || registrationUrl || profileUrl;

    const header = (
        <>
            <Avatar tenant={current} fallback={admin.name} />
            <span className="grid flex-1 text-start leading-tight">
                <span className="truncate font-semibold tracking-tight">{current?.name ?? admin.name}</span>
                {current && <span className="truncate text-xs text-muted-foreground">{admin.name}</span>}
            </span>
            {hasMenu && <ChevronsUpDown className="ms-auto text-muted-foreground" />}
        </>
    );

    return (
        <SidebarMenu>
            <SidebarMenuItem>
                {hasMenu ? (
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <SidebarMenuButton
                                size="lg"
                                tooltip={current?.name ?? admin.name}
                                aria-label={t('tenant.switch')}
                            >
                                {header}
                            </SidebarMenuButton>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent
                            align="start"
                            side={isMobile ? 'bottom' : activeDirection() === 'rtl' ? 'left' : 'right'}
                            className="min-w-60"
                        >
                            {current && (
                                <DropdownMenuItem asChild>
                                    <TenantLink href={current.url}>
                                        <Check className="text-brand" />{' '}
                                        <span className="truncate">{current.name}</span>
                                    </TenantLink>
                                </DropdownMenuItem>
                            )}
                            {others.length > 0 && (
                                <>
                                    <DropdownMenuSeparator />
                                    <DropdownMenuLabel className="text-xs font-normal text-muted-foreground">
                                        {t('tenant.switch_to')}
                                    </DropdownMenuLabel>
                                    {others.map((other) => (
                                        <DropdownMenuItem key={other.slug} asChild>
                                            <TenantLink href={other.url}>
                                                <span className="truncate">{other.name}</span>
                                            </TenantLink>
                                        </DropdownMenuItem>
                                    ))}
                                </>
                            )}
                            {(profileUrl || registrationUrl) && <DropdownMenuSeparator />}
                            {profileUrl && (
                                <DropdownMenuItem asChild>
                                    <Link href={profileUrl}>
                                        <Settings /> {t('tenant.settings')}
                                    </Link>
                                </DropdownMenuItem>
                            )}
                            {registrationUrl && (
                                <DropdownMenuItem asChild>
                                    <Link href={registrationUrl}>
                                        <Plus /> {t('tenant.new')}
                                    </Link>
                                </DropdownMenuItem>
                            )}
                        </DropdownMenuContent>
                    </DropdownMenu>
                ) : (
                    <SidebarMenuButton size="lg" asChild tooltip={current?.name ?? admin.name}>
                        <Link href={admin.path}>{header}</Link>
                    </SidebarMenuButton>
                )}
            </SidebarMenuItem>
        </SidebarMenu>
    );
}
