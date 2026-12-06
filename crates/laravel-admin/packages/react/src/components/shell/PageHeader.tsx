import type { ReactNode } from 'react';
import RenderHook from './RenderHook';

interface PageHeaderProps {
    title: string;
    description?: string;
    actions?: ReactNode;
}

export default function PageHeader({ title, description, actions }: PageHeaderProps) {
    return (
        <header className="mb-6 flex flex-wrap items-end justify-between gap-x-4 gap-y-3">
            <div className="min-w-0">
                <h1 className="text-2xl font-semibold tracking-tight text-balance">{title}</h1>
                {description && <p className="mt-1 text-sm text-pretty text-muted-foreground">{description}</p>}
            </div>
            <div className="flex flex-wrap items-center gap-2 empty:hidden">
                {actions}
                <RenderHook name="page.header.actions" />
            </div>
        </header>
    );
}
