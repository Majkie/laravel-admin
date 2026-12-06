import { activeDirection, activeLocale, directionOf, setI18n } from '@laravel-admin/core';
import type { AdminTheme, Direction, I18nShared } from '@laravel-admin/core';
import { Direction as RadixDirection } from 'radix-ui';
import { useEffect, useLayoutEffect, type ReactNode } from 'react';
import { applyStoredTheme, configureTheme } from '../../theme';

interface ShellInput {
    locale?: string;
    dir?: Direction;
    theme?: AdminTheme;
}

const useBeforePaint = typeof window === 'undefined' ? useEffect : useLayoutEffect;

export function useShell({ locale, dir, theme }: ShellInput, i18n?: I18nShared) {
    if (i18n) setI18n(i18n);
    else if (locale && locale !== activeLocale()) setI18n({ locale, dir: dir ?? directionOf(locale) });
    configureTheme(theme?.darkMode ?? 'auto', theme?.darkModeToggle ?? true);

    useBeforePaint(() => {
        const root = document.documentElement;
        const code = locale ?? activeLocale();
        root.lang = code;
        root.dir = dir ?? directionOf(code);
        applyStoredTheme();
        if (theme?.favicon) {
            const link = document.querySelector<HTMLLinkElement>('link[rel~="icon"]');
            if (link && link.getAttribute('href') !== theme.favicon) link.setAttribute('href', theme.favicon);
        }
    }, [locale, dir, theme?.favicon]);
}

export function ShellDirection({ dir, children }: { dir?: Direction; children: ReactNode }) {
    return <RadixDirection.Provider dir={dir ?? activeDirection()}>{children}</RadixDirection.Provider>;
}

export function ShellHead({ theme }: { theme?: AdminTheme }) {
    if (!theme) return null;
    return (
        <>
            {theme.css && <style data-laravel-admin-theme dangerouslySetInnerHTML={{ __html: theme.css }} />}
            {theme.fontUrl && <link rel="stylesheet" href={theme.fontUrl} precedence="default" />}
        </>
    );
}
