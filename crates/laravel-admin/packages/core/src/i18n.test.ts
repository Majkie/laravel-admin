import { beforeEach, describe, expect, it } from 'vitest';
import { choosePlural, directionOf, intlLocale, label, localizeWallDate, setI18n, t, translate } from './i18n';
import { formatDecimal } from './table/columns';

describe('i18n', () => {
    beforeEach(() => setI18n({ locale: 'en', messages: {} }));

    it('interpolates params and falls back to the given text, then the key', () => {
        setI18n({ locale: 'en', messages: { greet: 'Hello {name}' } });
        expect(t('greet', { name: 'Ada' })).toBe('Hello Ada');
        expect(t('missing.key', {}, 'Fallback {n}')).toBe('Fallback {n}');
        expect(t('missing.key')).toBe('missing.key');
        expect(t('greet')).toBe('Hello {name}');
    });

    it('picks plural forms by the locale rules', () => {
        const english = 'one:{count} item|other:{count} items';
        expect(translate({ k: english }, 'en', 'k', { count: 1 })).toBe('1 item');
        expect(translate({ k: english }, 'en', 'k', { count: 5 })).toBe('5 items');
        const czech = 'one:{count} položka|few:{count} položky|other:{count} položek';
        expect(translate({ k: czech }, 'cs', 'k', { count: 1 })).toBe('1 položka');
        expect(translate({ k: czech }, 'cs', 'k', { count: 3 })).toBe('3 položky');
        expect(translate({ k: czech }, 'cs', 'k', { count: 8 })).toBe('8 položek');
    });

    it('supports positional forms and exact counts', () => {
        expect(choosePlural('{count} item|{count} items', 1, 'en')).toBe('{count} item');
        expect(choosePlural('{count} item|{count} items', 2, 'en')).toBe('{count} items');
        expect(choosePlural('=0:none|one:one|other:many', 0, 'en')).toBe('none');
    });

    it('picks the arabic forms', () => {
        const message = 'zero:z|one:o|two:t|few:f|many:m|other:x';
        expect(choosePlural(message, 0, 'ar')).toBe('z');
        expect(choosePlural(message, 2, 'ar')).toBe('t');
        expect(choosePlural(message, 5, 'ar')).toBe('f');
        expect(choosePlural(message, 20, 'ar')).toBe('m');
    });

    it('translates a label only when it is a key', () => {
        setI18n({ locale: 'cs', messages: { 'posts.title': 'Název' } });
        expect(label('posts.title')).toBe('Název');
        expect(label('Title')).toBe('Title');
    });

    it('derives the direction from the language', () => {
        expect(directionOf('ar')).toBe('rtl');
        expect(directionOf('he-IL')).toBe('rtl');
        expect(directionOf('cs')).toBe('ltr');
    });

    it('formats numbers and dates with the active locale', () => {
        expect(intlLocale('en')).toBe('en-US');
        setI18n({ locale: 'cs', messages: {} });
        expect(formatDecimal(1234.5, 1)).toBe(
            new Intl.NumberFormat('cs', { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(1234.5),
        );
        expect(localizeWallDate('2026-12-05 10:30')).toBe(
            new Intl.DateTimeFormat('cs', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' }).format(
                new Date(Date.UTC(2026, 11, 5, 10, 30)),
            ),
        );
        expect(localizeWallDate('nonsense')).toBe('nonsense');
    });
});
