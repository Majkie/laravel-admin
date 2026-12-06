export const BROWSER_TIMEZONE = 'browser';

export function browserTimezone(): string {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
}

export function isTimezone(name: string): boolean {
    try {
        new Intl.DateTimeFormat('en-US', { timeZone: name });
        return true;
    } catch {
        return false;
    }
}

export function resolveTimezone(field: unknown, panel: unknown, browser: string = browserTimezone()): string {
    for (const candidate of [field, panel]) {
        if (typeof candidate !== 'string' || candidate === '') continue;
        if (candidate === BROWSER_TIMEZONE) return browser;
        if (isTimezone(candidate)) return candidate;
    }
    return 'UTC';
}

interface Wall {
    year: number;
    month: number;
    day: number;
    hour: number;
    minute: number;
    second: number;
}

function wallClock(time: number, timezone: string): Wall {
    const parts = new Intl.DateTimeFormat('en-US', {
        timeZone: timezone,
        hourCycle: 'h23',
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
    }).formatToParts(new Date(time));
    const read = (type: string) => Number(parts.find((part) => part.type === type)?.value ?? 0);
    return {
        year: read('year'),
        month: read('month'),
        day: read('day'),
        hour: read('hour'),
        minute: read('minute'),
        second: read('second'),
    };
}

function asUtc(wall: Wall): number {
    return Date.UTC(wall.year, wall.month - 1, wall.day, wall.hour, wall.minute, wall.second);
}

function offsetAt(time: number, timezone: string): number {
    return asUtc(wallClock(time, timezone)) - Math.floor(time / 1000) * 1000;
}

const pad = (value: number, length = 2) => String(value).padStart(length, '0');

function timestamp(value: unknown): number | null {
    if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}T.*(?:Z|[+-]\d{2}:?\d{2})$/i.test(value)) return null;
    const time = Date.parse(value);
    return Number.isNaN(time) ? null : time;
}

export function utcToLocalInput(value: unknown, timezone: string, seconds = false): string {
    const time = timestamp(value);
    if (time === null) return '';
    const wall = wallClock(time, timezone);
    const date = `${pad(wall.year, 4)}-${pad(wall.month)}-${pad(wall.day)}`;
    return `${date}T${pad(wall.hour)}:${pad(wall.minute)}${seconds ? `:${pad(wall.second)}` : ''}`;
}

export function localInputToUtc(text: string, timezone: string): string {
    const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2}))?$/.exec(text);
    if (!match) return '';
    const [year, month, day, hour, minute, second] = match.slice(1).map((part) => Number(part ?? 0));
    const wall = Date.UTC(year, month - 1, day, hour, minute, second);
    const first = wall - offsetAt(wall, timezone);
    const settled = wall - offsetAt(first, timezone);
    const resolved = offsetAt(settled, timezone) === offsetAt(first, timezone) ? settled : first;
    return new Date(resolved).toISOString().replace(/\.\d{3}Z$/, 'Z');
}

export function formatDateIn(value: unknown, format: 'date' | 'datetime', timezone: string): string | null {
    const time = timestamp(value);
    if (time === null) return null;
    const local = utcToLocalInput(new Date(time).toISOString(), timezone);
    return format === 'date' ? local.slice(0, 10) : local.replace('T', ' ');
}
