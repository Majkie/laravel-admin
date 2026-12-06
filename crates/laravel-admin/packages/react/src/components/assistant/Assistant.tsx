import { activeDirection, t } from '@laravel-admin/core';
import type { AssistantShared } from '@laravel-admin/core';
import { Sparkles } from 'lucide-react';
import {
    lazy,
    Suspense,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
    type KeyboardEvent,
    type PointerEvent,
} from 'react';
import { useIsMobile } from '../../hooks/useMobile';
import { cn } from '../../lib/utils';
import { Button } from '../ui/button';
import IconTooltip from '../ui/icon-tooltip';
import { Sheet, SheetContent, SheetDescription, SheetTitle } from '../ui/sheet';
import { Skeleton } from '../ui/skeleton';
import {
    ASSISTANT_PANEL_ID,
    ASSISTANT_TITLE_ID,
    ASSISTANT_TRIGGER_ID,
    configureAssistant,
    setAssistantOpen,
    setAssistantWidth,
    toggleAssistant,
    useAssistant,
} from './store';

const AssistantBody = lazy(() => import('./AssistantBody'));

const SHORTCUT = 'j';
const STEP = 24;

const useBeforePaint = typeof window === 'undefined' ? useEffect : useLayoutEffect;

function shortcutHint(): string {
    if (typeof navigator === 'undefined') return '';
    return /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘J' : 'Ctrl+J';
}

export function AssistantTrigger({ ai }: { ai: AssistantShared }) {
    const open = useAssistant((state) => state.open);
    const [hint, setHint] = useState('');

    useEffect(() => {
        setHint(shortcutHint());
        function onKeyDown(event: globalThis.KeyboardEvent) {
            if (event.key.toLowerCase() !== SHORTCUT || !(event.metaKey || event.ctrlKey) || event.altKey) return;
            event.preventDefault();
            toggleAssistant();
        }
        document.addEventListener('keydown', onKeyDown);
        return () => document.removeEventListener('keydown', onKeyDown);
    }, []);

    return (
        <IconTooltip label={hint === '' ? ai.name : `${ai.name} · ${hint}`}>
            <Button
                id={ASSISTANT_TRIGGER_ID}
                variant="ghost"
                size="icon-sm"
                aria-label={t('ai.toggle', { name: ai.name })}
                aria-expanded={open}
                aria-controls={ASSISTANT_PANEL_ID}
                aria-keyshortcuts="Meta+J Control+J"
                onClick={toggleAssistant}
                className={cn('text-muted-foreground', open && 'bg-accent text-accent-foreground')}
            >
                <Sparkles aria-hidden />
            </Button>
        </IconTooltip>
    );
}

function Loading() {
    return (
        <div className="flex h-full flex-col gap-3 p-4" role="status" aria-label={t('common.loading')}>
            <Skeleton className="h-5 w-32" />
            <Skeleton className="mt-6 h-4 w-full" />
            <Skeleton className="h-4 w-4/5" />
            <Skeleton className="h-4 w-3/5" />
        </div>
    );
}

function Resizer({ width, onDragging }: { width: number; onDragging: (dragging: boolean) => void }) {
    const origin = useRef<{ x: number; width: number } | null>(null);

    function onPointerDown(event: PointerEvent<HTMLDivElement>) {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        origin.current = { x: event.clientX, width };
        document.body.style.userSelect = 'none';
        onDragging(true);
    }

    function onPointerMove(event: PointerEvent<HTMLDivElement>) {
        if (origin.current === null) return;
        const travelled = origin.current.x - event.clientX;
        setAssistantWidth(origin.current.width + (activeDirection() === 'rtl' ? -travelled : travelled), false);
    }

    function release() {
        if (origin.current === null) return;
        origin.current = null;
        document.body.style.userSelect = '';
        onDragging(false);
        setAssistantWidth(width, true);
    }

    function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
        if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
        event.preventDefault();
        const grow = (event.key === 'ArrowLeft') !== (activeDirection() === 'rtl');
        setAssistantWidth(width + (grow ? STEP : -STEP), true);
    }

    return (
        <div
            role="separator"
            tabIndex={0}
            aria-orientation="vertical"
            aria-label={t('ai.resize')}
            aria-valuenow={width}
            aria-valuemin={320}
            aria-valuemax={720}
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={release}
            onPointerCancel={release}
            onKeyDown={onKeyDown}
            className="absolute inset-y-0 start-0 z-10 w-2 -translate-x-1/2 cursor-col-resize touch-none outline-none after:absolute after:inset-y-0 after:start-1/2 after:w-0.5 after:-translate-x-1/2 after:transition-colors hover:after:bg-border focus-visible:after:bg-ring active:after:bg-ring rtl:translate-x-1/2 rtl:after:translate-x-1/2"
        />
    );
}

export default function AssistantPanel({ ai, scope }: { ai: AssistantShared; scope: string }) {
    const open = useAssistant((state) => state.open);
    const width = useAssistant((state) => state.width);
    const isMobile = useIsMobile();
    const [mounted, setMounted] = useState(false);
    const [dragging, setDragging] = useState(false);

    useBeforePaint(() => configureAssistant(ai, scope), [ai, scope]);

    if (open && !mounted) setMounted(true);

    const body = mounted ? (
        <Suspense fallback={<Loading />}>
            <AssistantBody ai={ai} />
        </Suspense>
    ) : null;

    if (isMobile) {
        return (
            <Sheet open={open} onOpenChange={setAssistantOpen}>
                <SheetContent
                    id={ASSISTANT_PANEL_ID}
                    side="end"
                    showCloseButton={false}
                    className="w-full gap-0 bg-sidebar p-0 text-sidebar-foreground sm:max-w-md"
                >
                    <SheetTitle className="sr-only">{ai.name}</SheetTitle>
                    <SheetDescription className="sr-only">{t('ai.description')}</SheetDescription>
                    {body}
                </SheetContent>
            </Sheet>
        );
    }

    return (
        <aside
            id={ASSISTANT_PANEL_ID}
            aria-labelledby={mounted ? ASSISTANT_TITLE_ID : undefined}
            aria-label={mounted ? undefined : ai.name}
            aria-hidden={!open}
            inert={!open}
            data-state={open ? 'open' : 'closed'}
            style={{ width: open ? width : 0 }}
            className={cn(
                'relative hidden h-svh shrink-0 text-sidebar-foreground md:block',
                !dragging && 'transition-[width] duration-200 ease-linear motion-reduce:transition-none',
            )}
        >
            <div className="h-full overflow-hidden">
                <div className="h-full bg-sidebar" style={{ width }}>
                    {body}
                </div>
            </div>
            {open && <Resizer width={width} onDragging={setDragging} />}
        </aside>
    );
}
