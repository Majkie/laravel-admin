import type { ReactNode } from 'react';

export interface WizardHost {
    validate: (names: string[]) => Promise<Record<string, string>>;
    busy?: boolean;
    settle?: () => Promise<void>;
    submitLabel: string;
    processing?: boolean;
    submitVariant?: 'primary' | 'danger';
    cancel?: ReactNode;
    persist?: boolean;
}
