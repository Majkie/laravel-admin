import { liveChannels } from '@laravel-admin/core';
import type { LiveShared } from '@laravel-admin/core';
import { useCallback, useMemo } from 'react';
import { useLiveReload } from './useLive';

const ADMIN = ['admin'];

export default function LiveNavigation({ live }: { live: LiveShared }) {
    const channels = useMemo(() => liveChannels(live, null), [live]);
    const props = useCallback(() => ADMIN, []);
    useLiveReload({ channels, props });
    return null;
}
