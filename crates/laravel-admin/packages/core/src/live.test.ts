import { describe, expect, it } from 'vitest';
import { liveChannels, memberColor, memberInitials, nextReload, presentOthers, touchesRecord } from './live';
import type { LiveShared } from './live';

const shared: LiveShared = {
    pollInterval: null,
    broadcast: null,
    channels: { posts: 'live.posts', tags: 'live.tags', users: 'live.users' },
    badges: ['tags', 'gone'],
    member: '7',
};

describe('liveChannels', () => {
    it('joins the page channels with the badge channels, once each', () => {
        expect(liveChannels(shared, { channels: { posts: 'live.posts', tags: 'live.tags' } })).toEqual([
            'live.posts',
            'live.tags',
        ]);
        expect(liveChannels(shared, null)).toEqual(['live.tags']);
        expect(liveChannels(null, { channels: { posts: 'live.posts' } })).toEqual([]);
    });
});

describe('touchesRecord', () => {
    const record = { resource: 'posts', key: '4', presence: null };

    it('matches the record itself and changes to unknown rows of its resource', () => {
        expect(touchesRecord({ resource: 'posts', key: '4', op: 'updated' }, record)).toBe(true);
        expect(touchesRecord({ resource: 'posts', key: null, op: 'changed' }, record)).toBe(true);
        expect(touchesRecord({ resource: 'posts', key: '5', op: 'updated' }, record)).toBe(false);
        expect(touchesRecord({ resource: 'tags', key: '4', op: 'updated' }, record)).toBe(false);
        expect(touchesRecord({ resource: 'posts', key: '4', op: 'updated' }, null)).toBe(false);
    });
});

describe('presentOthers', () => {
    it('leaves out the user and repeated members, sorted by name', () => {
        const members = [
            { id: '7', name: 'Me' },
            { id: '2', name: 'Zoe' },
            { id: '1', name: 'Adam' },
            { id: '2', name: 'Zoe' },
        ];
        expect(presentOthers(members, '7').map((member) => member.name)).toEqual(['Adam', 'Zoe']);
    });
});

describe('members', () => {
    it('have stable colors and initials', () => {
        expect(memberColor('42')).toBe(memberColor('42'));
        expect(memberColor('42')).toBeLessThan(6);
        expect(memberInitials('Ada Lovelace')).toBe('AL');
        expect(memberInitials('  plato ')).toBe('P');
        expect(memberInitials('Jean Luc Picard')).toBe('JP');
        expect(memberInitials('')).toBe('?');
    });
});

describe('nextReload', () => {
    it('waits for a quiet moment after the first event', () => {
        expect(nextReload(10_000, 0, 10_000)).toBe(150);
    });

    it('keeps a second between reloads', () => {
        expect(nextReload(10_200, 10_000, 10_200)).toBe(800);
    });

    it('does not starve under a stream of events', () => {
        expect(nextReload(10_950, 0, 10_000)).toBe(50);
        expect(nextReload(11_200, 0, 10_000)).toBe(0);
    });
});
