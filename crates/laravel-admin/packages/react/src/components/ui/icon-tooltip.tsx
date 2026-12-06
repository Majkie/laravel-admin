import type { ReactElement } from 'react';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from './tooltip';

/** Wraps an icon-only control in a tooltip naming it; renders the control alone without a label. */
export default function IconTooltip({ label, children }: { label?: string; children: ReactElement }) {
    if (!label) return children;
    return (
        <TooltipProvider delayDuration={300}>
            <Tooltip>
                <TooltipTrigger asChild>{children}</TooltipTrigger>
                <TooltipContent sideOffset={4}>{label}</TooltipContent>
            </Tooltip>
        </TooltipProvider>
    );
}
