/** Moves the item at `from` to position `to`, clamped to the list; returns the list itself when nothing moves. */
export function moveItem<T>(items: readonly T[], from: number, to: number): T[] {
    const target = Math.max(0, Math.min(items.length - 1, to));
    const result = [...items];
    if (from < 0 || from >= items.length || from === target) return result;
    const [moved] = result.splice(from, 1);
    result.splice(target, 0, moved);
    return result;
}

/** Whether two lists hold the same items in the same order. */
export function sameOrder<T>(a: readonly T[], b: readonly T[]): boolean {
    return a.length === b.length && a.every((item, index) => item === b[index]);
}

/**
 * Where the dragged row ends up: how many of the other rows have their middle above `y`, the dragged row's
 * center. `bounds` are the rows' `[top, bottom]` before the drag, and `from` is the dragged row's index.
 */
export function dropIndex(bounds: readonly (readonly [number, number])[], from: number, y: number): number {
    return bounds.filter(([top, bottom], index) => index !== from && (top + bottom) / 2 < y).length;
}

/** The keyboard direction of a reorder key: arrows move one row, Home and End to the ends. */
export function keyboardTarget(key: string, index: number, count: number): number | null {
    switch (key) {
        case 'ArrowUp':
            return Math.max(0, index - 1);
        case 'ArrowDown':
            return Math.min(count - 1, index + 1);
        case 'Home':
            return 0;
        case 'End':
            return count - 1;
        default:
            return null;
    }
}
