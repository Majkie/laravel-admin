import { FOCUS_WHISPER, memberColor, memberInitials, presentOthers, t } from '@laravel-admin/core';
import type { FocusWhisper, LiveRecord, PresenceMember } from '@laravel-admin/core';
import {
    createContext,
    useCallback,
    useContext,
    useEffect,
    useMemo,
    useRef,
    useState,
    type CSSProperties,
    type ReactNode,
} from 'react';
import { useSocket } from '../../hooks/useSocket';
import type { PresenceRoom } from '../../lib/socket';
import { cn } from '../../lib/utils';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '../ui/tooltip';
import { useLiveShared } from './useLive';

export interface Presence {
    others: PresenceMember[];
    editing: Record<string, PresenceMember[]>;
    focus: (field: string | null) => void;
}

const absent: Presence = { others: [], editing: {}, focus: () => {} };
const PresenceContext = createContext<Presence>(absent);
const GREETING_DELAY = 400;
const BLUR_DELAY = 200;

export function usePresence(): Presence {
    return useContext(PresenceContext);
}

export function presenceStyle(member: PresenceMember): CSSProperties {
    return { '--presence': `var(--presence-${memberColor(member.id)})` } as CSSProperties;
}

export function PresenceProvider({ record, children }: { record?: LiveRecord | null; children: ReactNode }) {
    const shared = useLiveShared();
    const channel = record?.presence ?? null;
    const socket = useSocket(channel ? shared?.broadcast : null);
    const self = shared?.member ?? null;
    const [members, setMembers] = useState<PresenceMember[]>([]);
    const [fields, setFields] = useState<Record<string, string>>({});
    const room = useRef<PresenceRoom | null>(null);
    const own = useRef<string | null>(null);
    const leaving = useRef<number | undefined>(undefined);

    useEffect(() => {
        if (!socket || !channel) return;
        let greeting: number | undefined;
        const announce = () => {
            if (self !== null) room.current?.whisper(FOCUS_WHISPER, { id: self, field: own.current });
        };
        const joined = socket.join<PresenceMember>(channel, {
            here: (present) => {
                setMembers(present);
                if (own.current !== null) announce();
            },
            joining: (member) => {
                setMembers((current) => [...current, member]);
                window.clearTimeout(greeting);
                greeting = window.setTimeout(announce, GREETING_DELAY);
            },
            leaving: (member) => {
                const id = String(member.id);
                setMembers((current) => current.filter((other) => String(other.id) !== id));
                setFields(({ [id]: _gone, ...rest }) => rest);
            },
            whispers: {
                [FOCUS_WHISPER]: ((whisper: FocusWhisper) => {
                    const id = String(whisper.id);
                    setFields(({ [id]: _previous, ...rest }) =>
                        typeof whisper.field === 'string' ? { ...rest, [id]: whisper.field } : rest,
                    );
                }) as never,
            },
        });
        room.current = joined;
        return () => {
            window.clearTimeout(greeting);
            room.current = null;
            joined.leave();
            setMembers([]);
            setFields({});
        };
    }, [socket, channel, self]);

    const focus = useCallback(
        (field: string | null) => {
            window.clearTimeout(leaving.current);
            const settle = () => {
                if (own.current === field) return;
                own.current = field;
                if (self !== null) room.current?.whisper(FOCUS_WHISPER, { id: self, field });
            };
            if (field === null) leaving.current = window.setTimeout(settle, BLUR_DELAY);
            else settle();
        },
        [self],
    );

    useEffect(() => () => window.clearTimeout(leaving.current), []);

    const value = useMemo<Presence>(() => {
        const others = presentOthers(members, self);
        const editing: Record<string, PresenceMember[]> = {};
        for (const member of others) {
            const field = fields[member.id];
            if (field !== undefined) (editing[field] ??= []).push(member);
        }
        return { others, editing, focus };
    }, [members, fields, self, focus]);

    return <PresenceContext value={value}>{children}</PresenceContext>;
}

const MAX_AVATARS = 4;

function Face({ member, className }: { member: PresenceMember; className?: string }) {
    return (
        <span
            style={presenceStyle(member)}
            className={cn(
                'flex size-7 items-center justify-center rounded-full bg-(--presence) text-[0.6875rem] font-semibold text-background ring-2 ring-background select-none',
                className,
            )}
        >
            {memberInitials(member.name)}
        </span>
    );
}

export function PresenceAvatars() {
    const { others, editing } = usePresence();
    if (others.length === 0) return null;
    const shown = others.slice(0, others.length > MAX_AVATARS ? MAX_AVATARS - 1 : MAX_AVATARS);
    const hidden = others.slice(shown.length);
    const busy = new Set(Object.values(editing).flatMap((group) => group.map((member) => member.id)));

    return (
        <TooltipProvider delayDuration={200}>
            <ul
                aria-label={t('live.also_here', { count: others.length })}
                className="flex items-center ps-1.5 motion-safe:animate-in motion-safe:fade-in"
            >
                {shown.map((member) => (
                    <li key={member.id} className="-ms-1.5">
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span
                                    tabIndex={0}
                                    className="block rounded-full outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
                                >
                                    <Face member={member} />
                                    <span className="sr-only">{member.name}</span>
                                </span>
                            </TooltipTrigger>
                            <TooltipContent sideOffset={6}>
                                {busy.has(member.id) ? t('live.is_editing', { name: member.name }) : member.name}
                            </TooltipContent>
                        </Tooltip>
                    </li>
                ))}
                {hidden.length > 0 && (
                    <li className="-ms-1.5">
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <span
                                    tabIndex={0}
                                    className="flex size-7 items-center justify-center rounded-full bg-muted text-[0.6875rem] font-semibold text-muted-foreground ring-2 ring-background outline-none select-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
                                >
                                    +{hidden.length}
                                </span>
                            </TooltipTrigger>
                            <TooltipContent sideOffset={6}>
                                {hidden.map((member) => member.name).join(', ')}
                            </TooltipContent>
                        </Tooltip>
                    </li>
                )}
            </ul>
        </TooltipProvider>
    );
}

export function FieldEditors({ members }: { members: PresenceMember[] }) {
    if (members.length === 0) return null;
    const [first, ...rest] = members;
    return (
        <span
            style={presenceStyle(first)}
            className="flex min-w-0 items-center gap-1 rounded-full bg-(--presence) px-2 py-0.5 text-[0.6875rem] leading-4 font-medium text-background shadow-xs motion-safe:animate-in motion-safe:fade-in motion-safe:zoom-in-95"
        >
            <span className="truncate">{first.name}</span>
            {rest.length > 0 && <span className="shrink-0 opacity-80">+{rest.length}</span>}
            <span className="sr-only">{t('live.editing_field')}</span>
        </span>
    );
}

export function LiveDot({ connected }: { connected: boolean }) {
    if (!connected) return null;
    return (
        <TooltipProvider delayDuration={200}>
            <Tooltip>
                <TooltipTrigger asChild>
                    <span
                        tabIndex={0}
                        className="flex h-7 items-center gap-1.5 rounded-full border bg-card px-2.5 text-xs font-medium text-muted-foreground outline-none select-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
                    >
                        <span className="relative flex size-1.5">
                            <span className="absolute inset-0 rounded-full bg-live motion-safe:animate-live-pulse" />
                            <span className="relative size-1.5 rounded-full bg-live" />
                        </span>
                        {t('live.label')}
                    </span>
                </TooltipTrigger>
                <TooltipContent sideOffset={6}>{t('live.hint')}</TooltipContent>
            </Tooltip>
        </TooltipProvider>
    );
}
