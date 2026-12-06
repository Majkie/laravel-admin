export const LIVE_EVENT = '.resource.changed';
export const FOCUS_WHISPER = 'focus';

export type LiveOperation = 'created' | 'updated' | 'deleted' | 'changed';

export interface LiveEvent {
    resource: string;
    key: string | null;
    op: LiveOperation;
}

export interface LiveBroadcast {
    key: string;
    endpoint: string;
    authEndpoint: string;
}

export interface LiveShared {
    pollInterval: number | null;
    broadcast: LiveBroadcast | null;
    channels: Record<string, string>;
    badges: string[];
    member: string | null;
}

export interface LiveRecord {
    resource: string;
    key: string;
    presence: string | null;
}

export interface PageLive {
    channels: Record<string, string>;
    record?: LiveRecord | null;
}

export interface PresenceMember {
    id: string;
    name: string;
}

export interface FocusWhisper {
    id: string;
    field: string | null;
}

export function liveChannels(shared: LiveShared | null | undefined, page: PageLive | null | undefined): string[] {
    if (!shared) return [];
    const badges = shared.badges.map((slug) => shared.channels[slug]).filter((name) => name !== undefined);
    return [...new Set([...Object.values(page?.channels ?? {}), ...badges])].sort();
}

export function touchesRecord(event: LiveEvent, record: LiveRecord | null | undefined): boolean {
    if (!record || event.resource !== record.resource) return false;
    return event.key === null || event.key === record.key;
}

export function presentOthers(members: PresenceMember[], self: string | null): PresenceMember[] {
    const seen = new Set<string>();
    const others: PresenceMember[] = [];
    for (const member of members) {
        const id = String(member.id);
        if (id === self || seen.has(id)) continue;
        seen.add(id);
        others.push({ id, name: member.name });
    }
    return others.sort((a, b) => a.name.localeCompare(b.name));
}

export const PRESENCE_COLORS = 6;

export function memberColor(id: string): number {
    let hash = 0;
    for (let index = 0; index < id.length; index += 1) hash = (hash * 31 + id.charCodeAt(index)) >>> 0;
    return hash % PRESENCE_COLORS;
}

function initial(word: string): string {
    const point = word.codePointAt(0);
    return point === undefined ? '' : String.fromCodePoint(point);
}

export function memberInitials(name: string): string {
    const words = name.trim().split(/\s+/).filter(Boolean);
    if (words.length === 0) return '?';
    const last = words.length > 1 ? initial(words[words.length - 1]) : '';
    return (initial(words[0]) + last).toUpperCase();
}

export function nextReload(now: number, lastRun: number, firstQueued: number, quiet = 150, spacing = 1000): number {
    const settled = now + quiet;
    const spaced = lastRun + spacing;
    const capped = firstQueued + spacing;
    return Math.max(0, Math.min(Math.max(settled, spaced), Math.max(capped, spaced)) - now);
}
