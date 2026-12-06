import type { LayoutNode } from '@laravel-admin/core';
import {
    activeDirection,
    currentStep,
    firstStepWithError,
    initialStep,
    neighbor,
    progress,
    reachableSteps,
    stepHasError,
    stepParam,
    stepsBefore,
    t,
    visibleSteps,
    withStepQuery,
    wizardSteps,
} from '@laravel-admin/core';
import type { WizardStep } from '@laravel-admin/core';
import { ArrowLeft, ArrowRight, Check, LoaderCircle } from 'lucide-react';
import { useCallback, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { Icon } from '../../icons';
import { cn } from '../../lib/utils';
import Button from '../Button';
import type { WizardHost } from './wizardHost';

export interface WizardProps {
    node: LayoutNode;
    values: Record<string, unknown>;
    errors: Record<string, string | undefined>;
    shown: Set<string>;
    host: WizardHost;
    renderStep: (node: LayoutNode) => ReactNode;
}

type Phase = 'complete' | 'current' | 'upcoming';

function search(persist: boolean): string {
    return persist && typeof window !== 'undefined' ? window.location.search : '';
}

export default function Wizard({ node, values, errors, shown, host, renderStep }: WizardProps) {
    const persist = host.persist !== false;
    const skippable = node.skippable === true;
    const headingId = useId();
    const statusId = useId();
    const all = useMemo(() => wizardSteps(node), [node]);
    const steps = useMemo(() => visibleSteps(all, values, shown), [all, values, shown]);
    const [key, setKey] = useState(() => initialStep(node, steps, search(persist)));
    const [passed, setPassed] = useState<ReadonlySet<string>>(() => stepsBefore(steps, key));
    const [direction, setDirection] = useState<1 | -1>(1);
    const [checking, setChecking] = useState(false);
    const [failure, setFailure] = useState<string | null>(null);
    const [attention, setAttention] = useState(0);
    const panel = useRef<HTMLDivElement>(null);
    const heading = useRef<HTMLHeadingElement>(null);
    const stepButtons = useRef<Record<string, HTMLButtonElement | null>>({});
    const failing = useRef<Set<string>>(new Set());

    const current = currentStep(steps, all, key);
    const shownKey = useRef(current?.key);
    const position = progress(steps, current?.key);
    const previous = current ? neighbor(steps, current.key, -1) : undefined;
    const following = current ? neighbor(steps, current.key, 1) : undefined;
    const reachable = useMemo(() => reachableSteps(steps, passed, skippable), [steps, passed, skippable]);

    const open = useCallback(
        (target: WizardStep, from: WizardStep | undefined) => {
            const forward = from === undefined || steps.indexOf(target) > steps.indexOf(from);
            setDirection(forward ? 1 : -1);
            setFailure(null);
            setKey(target.key);
        },
        [steps],
    );

    useEffect(() => {
        if (!persist || !current || typeof window === 'undefined') return;
        const named = new URLSearchParams(window.location.search).has(stepParam(node));
        if (!named && current.key === steps[0]?.key) return;
        const next = withStepQuery(window.location.search, stepParam(node), current.key);
        if (next !== window.location.search) {
            window.history.replaceState(
                window.history.state,
                '',
                `${window.location.pathname}${next}${window.location.hash}`,
            );
        }
    }, [current?.key, persist]);

    useEffect(() => {
        if (shownKey.current === current?.key) return;
        shownKey.current = current?.key;
        heading.current?.focus();
    }, [current?.key]);

    useEffect(() => {
        if (attention === 0) return;
        const invalid = panel.current?.querySelector<HTMLElement>('[aria-invalid="true"]');
        invalid?.focus();
    }, [attention]);

    useEffect(() => {
        const now = new Set(steps.filter((step) => stepHasError(step, errors)).map((step) => step.key));
        const added = steps.find((step) => now.has(step.key) && !failing.current.has(step.key));
        failing.current = now;
        if (added && current && !now.has(current.key)) {
            const target = firstStepWithError(steps, errors) ?? added;
            open(target, current);
            setAttention((count) => count + 1);
        }
    }, [errors]);

    async function next() {
        if (!current || !following || checking) return;
        if (!skippable) {
            setChecking(true);
            setFailure(null);
            let found: Record<string, string>;
            try {
                await host.settle?.();
                found = await host.validate(current.fieldNames);
            } catch {
                setChecking(false);
                setFailure(t('wizard.check_failed'));
                return;
            }
            setChecking(false);
            if (Object.keys(found).length > 0) {
                setAttention((count) => count + 1);
                return;
            }
            setPassed((existing) => new Set(existing).add(current.key));
        }
        open(following, current);
    }

    function back() {
        if (current && previous) open(previous, current);
    }

    function onStepKeyDown(event: KeyboardEvent<HTMLButtonElement>, index: number) {
        const last = steps.length - 1;
        const target =
            event.key === (activeDirection() === 'rtl' ? 'ArrowLeft' : 'ArrowRight') || event.key === 'ArrowDown'
                ? Math.min(index + 1, last)
                : event.key === (activeDirection() === 'rtl' ? 'ArrowRight' : 'ArrowLeft') || event.key === 'ArrowUp'
                  ? Math.max(index - 1, 0)
                  : event.key === 'Home'
                    ? 0
                    : event.key === 'End'
                      ? last
                      : null;
        if (target === null) return;
        event.preventDefault();
        stepButtons.current[steps[target].key]?.focus();
    }

    function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
        const target = event.target as HTMLElement;
        if (!event.currentTarget.contains(target)) return;
        if (event.key !== 'Enter' || event.defaultPrevented || !following) return;
        if (target.tagName !== 'INPUT' || (target as HTMLInputElement).type === 'checkbox') return;
        event.preventDefault();
        void next();
    }

    if (!current) return null;

    const phase = (step: WizardStep): Phase =>
        step.key === current.key ? 'current' : passed.has(step.key) ? 'complete' : 'upcoming';
    const summary = t('wizard.summary', { position: position.position, total: position.total, label: current.label });

    return (
        <div className="rounded-xl border bg-card text-card-foreground shadow-xs" onKeyDown={onKeyDown}>
            <div className="flex flex-col gap-4 border-b p-4 sm:p-5">
                <nav aria-label={t('wizard.steps')}>
                    <ol className="flex flex-col gap-1 md:flex-row md:gap-2">
                        {steps.map((step, index) => {
                            const state = phase(step);
                            const enabled = reachable.has(step.key);
                            const invalid = stepHasError(step, errors);
                            return (
                                <li key={step.key} className="min-w-0 md:flex-1">
                                    <button
                                        type="button"
                                        ref={(element) => {
                                            stepButtons.current[step.key] = element;
                                        }}
                                        aria-current={state === 'current' ? 'step' : undefined}
                                        aria-disabled={enabled ? undefined : true}
                                        onClick={() => enabled && state !== 'current' && open(step, current)}
                                        onKeyDown={(event) => onStepKeyDown(event, index)}
                                        className={cn(
                                            'flex w-full items-center gap-3 rounded-lg px-2 py-2 text-start outline-none transition-colors focus-visible:ring-[3px] focus-visible:ring-ring/50 motion-reduce:transition-none',
                                            enabled ? 'hover:bg-accent' : 'cursor-not-allowed opacity-60',
                                            state === 'current' && 'bg-accent/60',
                                        )}
                                    >
                                        <span
                                            aria-hidden
                                            className={cn(
                                                'flex size-7 shrink-0 items-center justify-center rounded-full border text-xs font-semibold tabular-nums',
                                                state === 'current' &&
                                                    'border-primary bg-primary text-primary-foreground',
                                                state === 'complete' && 'border-primary text-primary',
                                                invalid && 'border-destructive text-destructive',
                                            )}
                                        >
                                            {state === 'complete' && !invalid ? (
                                                <Check className="size-4" />
                                            ) : step.icon ? (
                                                <Icon name={step.icon} className="size-4" />
                                            ) : (
                                                index + 1
                                            )}
                                        </span>
                                        <span className="min-w-0">
                                            <span className="block truncate text-sm font-medium">{step.label}</span>
                                            {step.description && (
                                                <span className="hidden truncate text-xs text-muted-foreground md:block">
                                                    {step.description}
                                                </span>
                                            )}
                                        </span>
                                        <span className="sr-only">
                                            {state === 'complete' ? ', completed' : ''}
                                            {invalid ? ', has errors' : ''}
                                        </span>
                                    </button>
                                </li>
                            );
                        })}
                    </ol>
                </nav>
                <div
                    role="progressbar"
                    aria-label={t('wizard.progress')}
                    aria-valuemin={1}
                    aria-valuemax={position.total}
                    aria-valuenow={position.position}
                    aria-valuetext={summary}
                    className="h-1.5 overflow-hidden rounded-full bg-muted"
                >
                    <div
                        className="h-full rounded-full bg-primary transition-[width] duration-300 ease-out motion-reduce:transition-none"
                        style={{ width: `${(position.position / position.total) * 100}%` }}
                    />
                </div>
            </div>
            <div
                key={current.key}
                ref={panel}
                role="group"
                aria-labelledby={headingId}
                className={cn(
                    'animate-in p-5 duration-200 fade-in-0 motion-reduce:animate-none sm:p-6',
                    direction === 1 ? 'slide-in-from-end-4' : 'slide-in-from-start-4',
                )}
            >
                <div className="mb-5">
                    <h3 id={headingId} ref={heading} tabIndex={-1} className="text-base font-semibold outline-none">
                        {current.label}
                    </h3>
                    {current.description && <p className="mt-1 text-sm text-muted-foreground">{current.description}</p>}
                </div>
                {renderStep(current.node)}
            </div>
            <div id={statusId} role="status" aria-live="polite" className="sr-only">
                {summary}
            </div>
            {failure && (
                <p role="alert" className="px-5 pb-3 text-sm text-destructive sm:px-6">
                    {failure}
                </p>
            )}
            <div className="flex flex-wrap items-center gap-2 rounded-b-xl border-t bg-muted/40 px-5 py-3 sm:px-6">
                {host.cancel}
                <div className="ms-auto flex items-center gap-2">
                    {previous && (
                        <Button variant="secondary" onClick={back} disabled={host.processing}>
                            <ArrowLeft className="rtl:-scale-x-100" aria-hidden />
                            {t('common.back')}
                        </Button>
                    )}
                    {following ? (
                        <Button key="next" onClick={() => void next()} disabled={checking || host.busy}>
                            {checking || host.busy ? (
                                <LoaderCircle className="animate-spin motion-reduce:animate-none" aria-hidden />
                            ) : null}
                            {t('common.next')}
                            {checking || host.busy ? null : <ArrowRight className="rtl:-scale-x-100" aria-hidden />}
                        </Button>
                    ) : (
                        <Button
                            key="submit"
                            type="submit"
                            variant={host.submitVariant ?? 'primary'}
                            disabled={host.processing}
                        >
                            {host.processing && (
                                <LoaderCircle className="animate-spin motion-reduce:animate-none" aria-hidden />
                            )}
                            {host.submitLabel}
                        </Button>
                    )}
                </div>
            </div>
        </div>
    );
}
