import type { Row } from '@laravel-admin/core';
import { dropIndex, keyboardTarget, moveItem, sameOrder, t } from '@laravel-admin/core';
import {
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
    type CSSProperties,
    type KeyboardEvent,
    type PointerEvent,
} from 'react';

interface Drag {
    key: string;
    from: number;
    startY: number;
    delta: number;
    over: number;
    height: number;
    settling: boolean;
    bounds: [number, number][];
}

interface Options {
    rows: Row[];
    enabled: boolean;
    label: (row: Row) => string;
    /** Saves the new order of the page's rows; `done(false)` puts the rows back. */
    onReorder: (keys: string[], done: (saved: boolean) => void) => void;
}

const SETTLE = 160;

function prefersReducedMotion() {
    return typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/**
 * Drag-and-drop and keyboard reordering for the rows of a page. Rows follow the pointer and the others slide
 * out of the way; the order is saved on drop. A handle that has focus picks a row up with Space or Enter,
 * moves it with the arrow keys, Home and End, drops it with Space or Enter, and puts it back with Escape.
 */
export default function useRowReorder({ rows, enabled, label, onReorder }: Options) {
    const [local, setLocal] = useState<string[] | null>(null);
    const [drag, setDrag] = useState<Drag | null>(null);
    const [grabbed, setGrabbed] = useState<{ key: string; origin: string[] } | null>(null);
    const [announcement, setAnnouncement] = useState('');
    const elements = useRef(new Map<string, HTMLElement>());
    const settle = useRef<number | null>(null);

    useEffect(() => {
        setLocal(null);
        setGrabbed(null);
    }, [rows]);
    useEffect(() => () => void (settle.current !== null && window.clearTimeout(settle.current)), []);

    const ordered = useMemo(() => {
        if (local === null) return rows;
        const byKey = new Map(rows.map((row) => [row.key, row]));
        const sorted = local.flatMap((key) => byKey.get(key) ?? []);
        return sorted.length === rows.length ? sorted : rows;
    }, [rows, local]);
    const keys = useMemo(() => ordered.map((row) => row.key), [ordered]);

    const commit = useCallback(
        (next: string[]) => {
            if (
                sameOrder(
                    next,
                    rows.map((row) => row.key),
                )
            ) {
                setLocal(null);
                return;
            }
            setLocal(next);
            onReorder(next, (saved) => {
                if (!saved) setLocal(null);
            });
        },
        [onReorder, rows],
    );

    function startDrag(event: PointerEvent<HTMLElement>, row: Row, index: number) {
        if (!enabled || event.button > 0 || drag !== null) return;
        const bounds = ordered.map((candidate): [number, number] => {
            const rect = elements.current.get(candidate.key)?.getBoundingClientRect();
            return rect ? [rect.top, rect.bottom] : [0, 0];
        });
        event.currentTarget.setPointerCapture(event.pointerId);
        setDrag({
            key: row.key,
            from: index,
            startY: event.clientY,
            delta: 0,
            over: index,
            height: bounds[index][1] - bounds[index][0],
            settling: false,
            bounds,
        });
    }

    function moveDrag(event: PointerEvent<HTMLElement>) {
        if (drag === null || drag.settling) return;
        const first = drag.bounds[0][0];
        const last = drag.bounds[drag.bounds.length - 1][1];
        const [top, bottom] = drag.bounds[drag.from];
        const delta = Math.max(first - top, Math.min(last - bottom, event.clientY - drag.startY));
        const center = (top + bottom) / 2 + delta;
        setDrag({ ...drag, delta, over: dropIndex(drag.bounds, drag.from, center) });
    }

    function endDrag(cancelled: boolean) {
        if (drag === null || drag.settling) return;
        const next = moveItem(keys, drag.from, drag.over);
        if (cancelled || sameOrder(next, keys)) {
            setDrag(null);
            return;
        }
        const target =
            drag.over > drag.from
                ? drag.bounds[drag.over][1] - drag.bounds[drag.from][1]
                : drag.bounds[drag.over][0] - drag.bounds[drag.from][0];
        const finish = () => {
            settle.current = null;
            setDrag(null);
            commit(next);
            setAnnouncement(
                t('reorder.moved', { label: label(ordered[drag.from]), position: drag.over + 1, total: keys.length }),
            );
        };
        if (prefersReducedMotion()) {
            finish();
            return;
        }
        setDrag({ ...drag, delta: target, settling: true });
        settle.current = window.setTimeout(finish, SETTLE);
    }

    function pressKey(event: KeyboardEvent<HTMLElement>, row: Row, index: number) {
        if (!enabled) return;
        if (event.key === ' ' || event.key === 'Enter') {
            event.preventDefault();
            if (grabbed === null) {
                setGrabbed({ key: row.key, origin: keys });
                setAnnouncement(t('reorder.picked_up', { label: label(row), position: index + 1, total: keys.length }));
            } else {
                setGrabbed(null);
                commit(keys);
                setAnnouncement(t('reorder.dropped', { label: label(row), position: index + 1, total: keys.length }));
            }
            return;
        }
        if (grabbed === null) return;
        if (event.key === 'Escape') {
            event.preventDefault();
            setLocal(grabbed.origin);
            setGrabbed(null);
            setAnnouncement(t('reorder.cancelled', { label: label(row) }));
            return;
        }
        const target = keyboardTarget(event.key, index, keys.length);
        if (target === null) return;
        event.preventDefault();
        if (target !== index) {
            setLocal(moveItem(keys, index, target));
            setAnnouncement(t('reorder.moved', { label: label(row), position: target + 1, total: keys.length }));
        }
    }

    function style(row: Row, index: number): CSSProperties | undefined {
        if (drag === null) return undefined;
        if (row.key === drag.key) {
            return {
                transform: `translateY(${drag.delta}px)`,
                position: 'relative',
                zIndex: 20,
                transition: drag.settling ? `transform ${SETTLE}ms ease-out` : 'none',
                boxShadow: drag.settling ? undefined : '0 8px 24px -8px rgb(0 0 0 / 0.35)',
            };
        }
        let shift = 0;
        if (drag.from < drag.over && index > drag.from && index <= drag.over) shift = -drag.height;
        if (drag.from > drag.over && index >= drag.over && index < drag.from) shift = drag.height;
        return {
            transform: shift === 0 ? undefined : `translateY(${shift}px)`,
            transition: `transform ${SETTLE}ms ease-out`,
        };
    }

    return {
        rows: ordered,
        announcement,
        dragging: drag?.key ?? null,
        grabbed: grabbed?.key ?? null,
        rowRef: (key: string) => (element: HTMLElement | null) => {
            if (element) elements.current.set(key, element);
            else elements.current.delete(key);
        },
        rowStyle: style,
        handleProps: (row: Row, index: number) => ({
            onPointerDown: (event: PointerEvent<HTMLElement>) => startDrag(event, row, index),
            onPointerMove: moveDrag,
            onPointerUp: () => endDrag(false),
            onPointerCancel: () => endDrag(true),
            onKeyDown: (event: KeyboardEvent<HTMLElement>) => pressKey(event, row, index),
            onBlur: () => {
                if (grabbed?.key === row.key) {
                    setLocal(grabbed.origin);
                    setGrabbed(null);
                }
            },
        }),
    };
}
