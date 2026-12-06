import { usePage } from '@inertiajs/react';
import { BROWSER_TIMEZONE, browserTimezone, resolveTimezone } from '@laravel-admin/core';
import type { AdminShared } from '@laravel-admin/core';
import { useEffect, useState } from 'react';

export function useTimezone(field?: unknown): string {
    const admin = usePage<{ admin?: AdminShared }>().props.admin;
    const panel = admin?.timezone;
    const wantsBrowser =
        field === BROWSER_TIMEZONE || ((field === undefined || field === null) && panel === BROWSER_TIMEZONE);
    const [browser, setBrowser] = useState('UTC');

    useEffect(() => {
        if (wantsBrowser) setBrowser(browserTimezone());
    }, [wantsBrowser]);

    return resolveTimezone(field, panel, browser);
}
