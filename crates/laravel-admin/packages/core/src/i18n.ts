export type Direction = 'ltr' | 'rtl';
export type Messages = Record<string, string>;
export type Params = Record<string, string | number | null | undefined>;

export interface I18nShared {
    locale: string;
    dir: Direction;
    messages: Messages;
}

const RTL_LANGUAGES = new Set(['ar', 'he', 'fa', 'ur', 'ps', 'sd', 'ug', 'yi', 'dv', 'ckb']);

export function directionOf(locale: string): Direction {
    return RTL_LANGUAGES.has(locale.toLowerCase().split(/[-_]/)[0]) ? 'rtl' : 'ltr';
}

let active: I18nShared = { locale: 'en', dir: 'ltr', messages: {} };

export function setI18n(next: Partial<I18nShared> & { locale: string }) {
    active = {
        locale: next.locale,
        dir: next.dir ?? directionOf(next.locale),
        messages: next.messages ?? (next.locale === active.locale ? active.messages : {}),
    };
}

export function activeDirection(): Direction {
    return active.dir;
}

export function activeLocale(): string {
    return active.locale;
}

export function intlLocale(locale = active.locale): string {
    return locale === 'en' ? 'en-US' : locale;
}

const CATEGORIES = ['zero', 'one', 'two', 'few', 'many', 'other'];

function pluralCategory(locale: string, count: number): string {
    try {
        return new Intl.PluralRules(intlLocale(locale)).select(count);
    } catch {
        return count === 1 ? 'one' : 'other';
    }
}

function interpolate(text: string, params: Params): string {
    return text.replace(/\{(\w+)\}/g, (whole, name: string) => {
        const value = params[name];
        return value === undefined || value === null ? whole : String(value);
    });
}

export function choosePlural(message: string, count: number, locale = active.locale): string {
    const forms = message.split('|').map((form) => {
        const match = /^\s*(=\d+|zero|one|two|few|many|other)\s*:([\s\S]*)$/.exec(form);
        return match ? { label: match[1], text: match[2] } : { label: null, text: form };
    });
    const exact = forms.find((form) => form.label === `=${count}`);
    if (exact) return exact.text.trim();
    const category = pluralCategory(locale, count);
    const named = forms.find((form) => form.label === category) ?? forms.find((form) => form.label === 'other');
    if (named) return named.text.trim();
    const positional = forms.filter((form) => form.label === null);
    const index = Math.min(CATEGORIES.indexOf(category) === 1 ? 0 : 1, positional.length - 1);
    return (positional[Math.max(index, 0)] ?? forms[forms.length - 1]).text.trim();
}

export function translate(
    messages: Messages,
    locale: string,
    key: string,
    params: Params = {},
    fallback?: string,
): string {
    const message = messages[key] ?? fallback;
    if (message === undefined) return key;
    const text =
        typeof params.count === 'number' && message.includes('|')
            ? choosePlural(message, params.count, locale)
            : message;
    return interpolate(text, params);
}

export function t(key: string, params: Params = {}, fallback?: string): string {
    return translate(active.messages, active.locale, key, params, fallback);
}

export function hasMessage(key: string): boolean {
    return key in active.messages;
}

export function label(text: string): string {
    return text in active.messages ? active.messages[text] : text;
}

export function formatLocalDate(value: string | number | Date, options?: Intl.DateTimeFormatOptions): string {
    const date = value instanceof Date ? value : new Date(value);
    if (Number.isNaN(date.getTime())) return String(value);
    return new Intl.DateTimeFormat(intlLocale(), options ?? { dateStyle: 'medium' }).format(date);
}

export function localizeWallDate(wall: string): string {
    const match = /^(\d{4})-(\d{2})-(\d{2})(?:[ T](\d{2}):(\d{2}))?/.exec(wall);
    if (!match) return wall;
    const [, year, month, day, hour, minute] = match;
    const date = new Date(Date.UTC(+year, +month - 1, +day, +(hour ?? 0), +(minute ?? 0)));
    const options: Intl.DateTimeFormatOptions =
        hour === undefined
            ? { dateStyle: 'medium', timeZone: 'UTC' }
            : { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' };
    return new Intl.DateTimeFormat(intlLocale(), options).format(date);
}
