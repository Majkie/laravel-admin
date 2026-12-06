import { router } from '@inertiajs/react';
import { nextReload } from '@laravel-admin/core';

const pending = new Set<string>();
let timer: number | undefined;
let lastRun = 0;
let firstQueued = 0;
let running = false;
let watching = false;
let path = '';

function run() {
    timer = undefined;
    if (pending.size === 0 || running) return;
    if (document.visibilityState !== 'visible') return;
    const only = [...pending];
    pending.clear();
    lastRun = Date.now();
    running = true;
    router.reload({
        only,
        showProgress: false,
        onFinish: () => {
            running = false;
            if (pending.size > 0) schedule();
        },
    });
}

function schedule() {
    const now = Date.now();
    window.clearTimeout(timer);
    timer = window.setTimeout(run, nextReload(now, lastRun, firstQueued));
}

function watch() {
    if (watching) return;
    watching = true;
    path = window.location.pathname;
    document.addEventListener('visibilitychange', () => {
        if (document.visibilityState === 'visible' && pending.size > 0) schedule();
    });
    router.on('navigate', () => {
        if (window.location.pathname === path) return;
        path = window.location.pathname;
        pending.clear();
        running = false;
        window.clearTimeout(timer);
        timer = undefined;
    });
}

export function queueReload(props: readonly string[]) {
    if (props.length === 0 || typeof window === 'undefined') return;
    watch();
    if (pending.size === 0) firstQueued = Date.now();
    for (const prop of props) pending.add(prop);
    if (document.visibilityState === 'visible') schedule();
}
