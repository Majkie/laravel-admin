import { describe, expect, it } from 'vitest';
import { formatDateIn, isTimezone, localInputToUtc, resolveTimezone, utcToLocalInput } from './timezone';

describe('resolving the time zone', () => {
    it('prefers the field, then the panel, then UTC', () => {
        expect(resolveTimezone('Asia/Tokyo', 'Europe/Berlin')).toBe('Asia/Tokyo');
        expect(resolveTimezone(null, 'Europe/Berlin')).toBe('Europe/Berlin');
        expect(resolveTimezone(undefined, undefined)).toBe('UTC');
    });

    it('uses the browser zone for "browser" and ignores unknown names', () => {
        expect(resolveTimezone('browser', 'Europe/Berlin', 'America/Chicago')).toBe('America/Chicago');
        expect(resolveTimezone('Not/AZone', 'Europe/Berlin')).toBe('Europe/Berlin');
        expect(isTimezone('Europe/Berlin')).toBe(true);
        expect(isTimezone('Mars/Base')).toBe(false);
    });
});

describe('UTC to local', () => {
    it('shows the wall clock of the zone', () => {
        expect(utcToLocalInput('2026-12-02T10:30:00Z', 'Europe/Berlin')).toBe('2026-12-02T11:30');
        expect(utcToLocalInput('2026-07-02T10:30:00Z', 'Europe/Berlin')).toBe('2026-07-02T12:30');
        expect(utcToLocalInput('2026-12-02T10:30:45Z', 'UTC', true)).toBe('2026-12-02T10:30:45');
        expect(utcToLocalInput('2026-12-02T01:30:00Z', 'America/New_York')).toBe('2026-12-01T20:30');
        expect(utcToLocalInput('nope', 'UTC')).toBe('');
    });

    it('follows the spring-forward boundary in New York', () => {
        expect(utcToLocalInput('2026-03-08T06:59:00Z', 'America/New_York')).toBe('2026-03-08T01:59');
        expect(utcToLocalInput('2026-03-08T07:00:00Z', 'America/New_York')).toBe('2026-03-08T03:00');
    });
});

describe('local to UTC', () => {
    it('converts the wall clock of the zone', () => {
        expect(localInputToUtc('2026-12-02T11:30', 'Europe/Berlin')).toBe('2026-12-02T10:30:00Z');
        expect(localInputToUtc('2026-07-02T12:30', 'Europe/Berlin')).toBe('2026-07-02T10:30:00Z');
        expect(localInputToUtc('2026-12-02T10:30', 'UTC')).toBe('2026-12-02T10:30:00Z');
        expect(localInputToUtc('', 'UTC')).toBe('');
    });

    it('uses the offset in force on each side of the spring-forward boundary', () => {
        expect(localInputToUtc('2026-03-08T01:59', 'America/New_York')).toBe('2026-03-08T06:59:00Z');
        expect(localInputToUtc('2026-03-08T03:00', 'America/New_York')).toBe('2026-03-08T07:00:00Z');
    });

    it('moves a time that does not exist forward', () => {
        expect(localInputToUtc('2026-03-08T02:30', 'America/New_York')).toBe('2026-03-08T07:30:00Z');
    });

    it('resolves the repeated hour of the fall-back boundary to its first occurrence', () => {
        expect(localInputToUtc('2026-11-01T01:30', 'America/New_York')).toBe('2026-11-01T05:30:00Z');
        expect(localInputToUtc('2026-11-01T00:59', 'America/New_York')).toBe('2026-11-01T04:59:00Z');
        expect(localInputToUtc('2026-11-01T02:00', 'America/New_York')).toBe('2026-11-01T07:00:00Z');
    });

    it('round-trips every half hour across both transitions', () => {
        for (const zone of ['America/New_York', 'Europe/Berlin', 'Australia/Lord_Howe']) {
            for (const start of [Date.UTC(2026, 2, 7), Date.UTC(2026, 9, 31)]) {
                for (let step = 0; step < 96; step++) {
                    const utc = new Date(start + step * 30 * 60_000).toISOString().replace('.000Z', 'Z');
                    const local = utcToLocalInput(utc, zone, true);
                    const back = localInputToUtc(local, zone);
                    expect(utcToLocalInput(back, zone, true)).toBe(local);
                    expect(Date.parse(back)).toBeLessThanOrEqual(Date.parse(utc));
                    expect(Date.parse(utc) - Date.parse(back)).toBeLessThanOrEqual(3_600_000);
                }
            }
        }
    });
});

describe('formatting in a zone', () => {
    it('formats dates and date-times', () => {
        expect(formatDateIn('2026-12-02T23:30:00Z', 'datetime', 'Asia/Tokyo')).toBe('2026-12-03 08:30');
        expect(formatDateIn('2026-12-02T23:30:00Z', 'date', 'Asia/Tokyo')).toBe('2026-12-03');
        expect(formatDateIn('2026-12-02', 'date', 'UTC')).toBeNull();
    });
});
