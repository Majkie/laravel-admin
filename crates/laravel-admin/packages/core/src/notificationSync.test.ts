import { describe, expect, it } from 'vitest';
import {
    applyDeleted,
    applyRead,
    ephemeral,
    isNew,
    mergeCreated,
    reconnectDelay,
    shouldPoll,
    socketTarget,
} from './notificationSync';
import type { StoredNotification } from './types';

const stored = (id: number, readAt: string | null = null): StoredNotification => ({
    id,
    title: `N${id}`,
    readAt,
    createdAt: '2026-01-01T00:00:00Z',
});

describe('mergeCreated', () => {
    it('puts a new notification first', () => {
        expect(mergeCreated([stored(2), stored(1)], stored(3)).map((item) => item.id)).toEqual([3, 2, 1]);
    });

    it('keeps the order by id when one arrives late', () => {
        expect(mergeCreated([stored(5), stored(1)], stored(3)).map((item) => item.id)).toEqual([5, 3, 1]);
    });

    it('ignores one that is already loaded', () => {
        const items = [stored(2), stored(1)];
        expect(mergeCreated(items, stored(2))).toBe(items);
    });
});

describe('applyRead', () => {
    it('marks one as read and leaves the others', () => {
        const items = applyRead([stored(2), stored(1)], 1, 'now');
        expect(items.map((item) => item.readAt)).toEqual([null, 'now']);
    });

    it('marks all unread ones, keeping the time of those already read', () => {
        const items = applyRead([stored(2), stored(1, 'earlier')], null, 'now');
        expect(items.map((item) => item.readAt)).toEqual(['now', 'earlier']);
    });
});

describe('applyDeleted', () => {
    it('removes one or all', () => {
        expect(applyDeleted([stored(2), stored(1)], 2).map((item) => item.id)).toEqual([1]);
        expect(applyDeleted([stored(2), stored(1)], null)).toEqual([]);
    });
});

describe('isNew', () => {
    it('is true once per id, and false for loaded ones', () => {
        const seen = new Set<number>();
        expect(isNew(seen, [stored(1)], 1)).toBe(false);
        expect(isNew(seen, [stored(1)], 2)).toBe(true);
        expect(isNew(seen, [stored(1)], 2)).toBe(false);
    });
});

describe('reconnectDelay', () => {
    it('backs off exponentially to a ceiling', () => {
        expect([0, 1, 2, 3, 4, 5, 9].map((attempt) => reconnectDelay(attempt, 1))).toEqual([
            1000, 2000, 4000, 8000, 16000, 30000, 30000,
        ]);
    });

    it('lowers the delay with a smaller jitter', () => {
        expect(reconnectDelay(2, 0)).toBe(3000);
    });
});

describe('shouldPoll', () => {
    it('polls only while the socket is not delivering', () => {
        expect(shouldPoll(30_000, false)).toBe(true);
        expect(shouldPoll(30_000, true)).toBe(false);
        expect(shouldPoll(null, false)).toBe(false);
    });
});

describe('socketTarget', () => {
    it('reads host, port and scheme from the endpoint', () => {
        expect(socketTarget({ endpoint: 'http://localhost:8080' })).toEqual({
            host: 'localhost',
            port: 8080,
            tls: false,
        });
        expect(socketTarget({ endpoint: 'https://ws.example.com' })).toEqual({
            host: 'ws.example.com',
            port: 443,
            tls: true,
        });
    });
});

describe('ephemeral', () => {
    it('keeps what a toast shows', () => {
        expect(ephemeral({ title: 'Hi', body: 'There', status: 'info', createdAt: 'x' } as never)).toMatchObject({
            title: 'Hi',
            body: 'There',
            status: 'info',
        });
    });
});
