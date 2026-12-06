import { useSyncExternalStore } from 'react';

export type Theme = 'light' | 'dark' | 'system';

const KEY = 'admin-theme';
const listeners = new Set<() => void>();

let initial: Theme = 'system';
let switchable = true;

/** The panel's colour scheme setting: what users start with, and whether they may change it. */
export function configureTheme(darkMode: 'auto' | 'light' | 'dark', toggle: boolean) {
    initial = darkMode === 'auto' ? 'system' : darkMode;
    switchable = toggle;
}

export function canSwitchTheme() {
    return switchable;
}

function read(): Theme {
    if (!switchable) return initial;
    const stored = window.localStorage.getItem(KEY);
    return stored === 'light' || stored === 'dark' || stored === 'system' ? stored : initial;
}

function apply(theme: Theme) {
    const root = document.documentElement;
    root.classList.toggle('light', theme === 'light');
    root.classList.toggle('dark', theme === 'dark');
}

/** Applies the stored choice; the layout calls this once it mounts. */
export function applyStoredTheme() {
    apply(read());
}

export function setTheme(theme: Theme) {
    if (!switchable) return;
    if (theme === 'system' && initial === 'system') window.localStorage.removeItem(KEY);
    else window.localStorage.setItem(KEY, theme);
    apply(theme);
    for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
    listeners.add(listener);
    return () => listeners.delete(listener);
}

/** The stored colour scheme. To avoid a flash before hydration, also run `themeScript` in the document head. */
export function useTheme(): [Theme, (theme: Theme) => void] {
    const theme = useSyncExternalStore<Theme>(subscribe, read, () => initial);
    return [theme, setTheme];
}

/** Inline in `<head>` so a stored light or dark choice applies before first paint. */
export const themeScript = `(function(){try{var t=localStorage.getItem('${KEY}');if(t==='light'||t==='dark')document.documentElement.classList.add(t)}catch(e){}})()`;
