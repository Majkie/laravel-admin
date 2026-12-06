export interface Registry<T> {
    register(type: string, component: T): void;
    get(type: string): T;
    has(type: string): boolean;
    types(): string[];
}

export function createRegistry<T>(kind = 'component'): Registry<T> {
    const entries = new Map<string, T>();

    return {
        register(type, component) {
            entries.set(type, component);
        },
        get(type) {
            const found = entries.get(type);
            if (found === undefined) {
                const known = [...entries.keys()].join(', ') || 'none';
                throw new Error(`No ${kind} registered for type "${type}". Known types: ${known}.`);
            }
            return found;
        },
        has: (type) => entries.has(type),
        types: () => [...entries.keys()],
    };
}
