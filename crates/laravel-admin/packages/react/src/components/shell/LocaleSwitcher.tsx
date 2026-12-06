import { router } from '@inertiajs/react';
import type { AdminLocale } from '@laravel-admin/core';
import { activeLocale, t } from '@laravel-admin/core';
import { ChevronDown, Languages } from 'lucide-react';
import { DropdownMenuLabel, DropdownMenuRadioGroup, DropdownMenuRadioItem } from '../ui/dropdown-menu';

interface LocaleSource {
    locales?: AdminLocale[];
    localeUrl?: string;
}

export function hasLocaleChoice({ locales, localeUrl }: LocaleSource): boolean {
    return Boolean(localeUrl) && (locales?.length ?? 0) > 1;
}

function switchTo(localeUrl: string, locale: string) {
    router.post(localeUrl, { locale }, { preserveScroll: true, preserveState: false });
}

export function LocaleItems({ locales = [], localeUrl }: LocaleSource) {
    if (!localeUrl || locales.length < 2) return null;
    return (
        <>
            <DropdownMenuLabel className="text-xs font-normal text-muted-foreground">
                {t('shell.language')}
            </DropdownMenuLabel>
            <DropdownMenuRadioGroup value={activeLocale()} onValueChange={(code) => switchTo(localeUrl, code)}>
                {locales.map((locale) => (
                    <DropdownMenuRadioItem key={locale.code} value={locale.code} lang={locale.code}>
                        {locale.label}
                    </DropdownMenuRadioItem>
                ))}
            </DropdownMenuRadioGroup>
        </>
    );
}

export function LocaleSelect({ locales = [], localeUrl }: LocaleSource) {
    if (!localeUrl || locales.length < 2) return null;
    return (
        <label className="flex items-center gap-2 text-sm text-muted-foreground">
            <Languages className="size-4" aria-hidden />
            <span className="sr-only">{t('shell.language')}</span>
            <span className="relative">
                <select
                    value={activeLocale()}
                    onChange={(event) => switchTo(localeUrl, event.target.value)}
                    className="h-8 appearance-none rounded-md border bg-card ps-2.5 pe-8 text-sm text-foreground shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
                >
                    {locales.map((locale) => (
                        <option key={locale.code} value={locale.code} lang={locale.code}>
                            {locale.label}
                        </option>
                    ))}
                </select>
                <ChevronDown
                    className="pointer-events-none absolute top-1/2 end-2.5 size-4 -translate-y-1/2 opacity-50"
                    aria-hidden
                />
            </span>
        </label>
    );
}
