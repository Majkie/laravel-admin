import { router } from '@inertiajs/react';
import { useContext, useEffect } from 'react';
import { WidgetsPropContext } from './context';

const quiet = { preserveScroll: true, preserveState: true, showProgress: false } as const;

export function reloadWidgets(prop: string | string[]) {
    router.reload({ only: [prop].flat(), ...quiet });
}

export function visitWidgets(
    url: string,
    prop: string | string[],
    callbacks: { onStart?: () => void; onFinish?: () => void } = {},
) {
    router.get(url, {}, { only: [prop].flat(), replace: true, ...quiet, ...callbacks });
}

/** Reloads the prop that holds the widget every `seconds`, while the tab is visible. */
export function useWidgetPolling(seconds: number | undefined) {
    const prop = useContext(WidgetsPropContext);

    useEffect(() => {
        if (!seconds) return;
        const timer = window.setInterval(() => {
            if (document.visibilityState === 'visible') reloadWidgets(prop);
        }, seconds * 1000);
        return () => window.clearInterval(timer);
    }, [seconds, prop]);
}
