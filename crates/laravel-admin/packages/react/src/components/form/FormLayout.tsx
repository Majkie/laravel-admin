import type { LayoutNode } from '@laravel-admin/core';
import { containerVisible, fieldError, gridColumns, layoutNodes, nodeFieldNames, spanOf } from '@laravel-admin/core';
import type { FormSchema } from '@laravel-admin/core';
import { ChevronDownIcon } from 'lucide-react';
import { useEffect, useId, useMemo, useState, type CSSProperties, type ReactNode } from 'react';
import { Icon } from '../../icons';
import { cn } from '../../lib/utils';
import { fields as fieldRegistry } from '../../registries';
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '../ui/collapsible';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '../ui/tabs';
import { FieldFrame } from './marks';
import type { FormField } from './useLiveForm';
import Wizard from './Wizard';
import type { WizardHost } from './wizardHost';

export interface FormLayoutProps {
    schema: FormSchema;
    /** The fields that are shown, with their status; a field missing from here is hidden. */
    fields: FormField[];
    values: Record<string, unknown>;
    /** Every error by path (`title`, `items.0.name`). */
    errors: Record<string, string | undefined>;
    onChange: (name: string, value: unknown) => void;
    onBlur?: (name: string) => void;
    wizard?: WizardHost;
}

interface Context extends FormLayoutProps {
    byName: Map<string, FormField>;
    shown: Set<string>;
}

/** The columns of a grid as CSS: one on a phone, `columns` from the md breakpoint. */
function gridStyle(columns: number): CSSProperties {
    return { '--cols': `repeat(${columns}, minmax(0, 1fr))` } as CSSProperties;
}

const gridClasses = 'grid grid-cols-1 gap-x-6 gap-y-6 md:grid-cols-(--cols)';

function spanStyle(span: number): CSSProperties | undefined {
    return span > 1 ? ({ '--span': `span ${span} / span ${span}` } as CSSProperties) : undefined;
}

/**
 * Arranges the fields of a form as its schema's layout says: a grid of fields, sections, fieldsets and tabs,
 * nested at will. A form without a layout is a single column of its fields.
 */
export default function FormLayout(props: FormLayoutProps) {
    const { schema, fields } = props;
    const context = useMemo<Context>(
        () => ({
            ...props,
            byName: new Map(fields.map((entry) => [entry.field.name, entry])),
            shown: new Set(fields.map((entry) => entry.field.name)),
        }),
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [props.schema, props.fields, props.values, props.errors, props.onChange, props.onBlur, props.wizard],
    );
    const nodes = useMemo(() => layoutNodes(schema), [schema]);
    const columns = gridColumns(schema.columns);

    return <Grid nodes={nodes} columns={columns} context={context} />;
}

function Grid({ nodes, columns, context }: { nodes: LayoutNode[]; columns: number; context: Context }) {
    const children = nodes.map((node, index) => (
        <Cell key={node.name ?? `${node.type}-${index}`} node={node} columns={columns} context={context} />
    ));
    return (
        <div className={gridClasses} style={gridStyle(columns)}>
            {children}
        </div>
    );
}

function Cell({ node, columns, context }: { node: LayoutNode; columns: number; context: Context }) {
    if (!isShown(node, context)) return null;
    // A container takes the whole row unless it says otherwise; a field takes one column.
    const fallback = node.type === 'field' ? undefined : 'full';
    const span = spanOf(node.columnSpan ?? fallback, columns);
    return (
        <div className={cn('min-w-0', span > 1 && 'md:col-(--span)')} style={spanStyle(span)}>
            <Node node={node} context={context} />
        </div>
    );
}

function isShown(node: LayoutNode, context: Context): boolean {
    if (node.type === 'field') return node.name !== undefined && context.shown.has(node.name);
    return (
        containerVisible(node.visibleWhen, context.values) &&
        nodeFieldNames(node).some((name) => context.shown.has(name))
    );
}

function Node({ node, context }: { node: LayoutNode; context: Context }) {
    switch (node.type) {
        case 'field':
            return <FieldCell name={node.name ?? ''} context={context} />;
        case 'section':
            return <Section node={node} context={context} />;
        case 'fieldset':
            return <Fieldset node={node} context={context} />;
        case 'tabs':
            return <TabsNode node={node} context={context} />;
        case 'wizard':
            return <WizardNode node={node} context={context} />;
        default:
            return <Grid nodes={node.children ?? []} columns={gridColumns(node.columns)} context={context} />;
    }
}

function FieldCell({ name, context }: { name: string; context: Context }) {
    const entry = context.byName.get(name);
    if (!entry) return null;
    const { field, disabled, pending } = entry;
    const Component = fieldRegistry.get(field.type);
    return (
        <FieldFrame field={field}>
            <Component
                field={field}
                value={context.values[name]}
                error={fieldError(context.errors, name)}
                errors={context.errors}
                disabled={disabled}
                pending={pending}
                values={context.values}
                onChange={(value) => context.onChange(name, value)}
                onBlur={() => context.onBlur?.(name)}
            />
        </FieldFrame>
    );
}

function Inner({ node, context }: { node: LayoutNode; context: Context }) {
    return <Grid nodes={node.children ?? []} columns={gridColumns(node.columns)} context={context} />;
}

function hasError(node: LayoutNode, context: Context): boolean {
    return nodeFieldNames(node).some((name) => fieldError(context.errors, name) !== undefined);
}

function Section({ node, context }: { node: LayoutNode; context: Context }) {
    const id = useId();
    const [open, setOpen] = useState(node.collapsed !== true);
    const invalid = hasError(node, context);
    // An error inside a collapsed section must not stay out of sight.
    useEffect(() => {
        if (invalid) setOpen(true);
    }, [invalid]);

    const heading: ReactNode = node.heading && (
        <div className="flex min-w-0 flex-1 items-center gap-2 text-start">
            {node.icon && <Icon name={node.icon} className="size-4 shrink-0 text-muted-foreground" />}
            <div className="min-w-0">
                <h2 id={id} className="text-base leading-tight font-semibold">
                    {node.heading}
                </h2>
                {node.description && <p className="mt-1 text-sm text-muted-foreground">{node.description}</p>}
            </div>
        </div>
    );

    return (
        <Collapsible open={node.collapsible ? open : true} onOpenChange={setOpen}>
            <section
                aria-labelledby={node.heading ? id : undefined}
                className="rounded-xl border bg-card text-card-foreground shadow-xs"
            >
                {heading && (
                    <div className={cn('flex items-start gap-2 px-5 pt-5 sm:px-6 sm:pt-6', open && 'pb-1')}>
                        {node.collapsible ? (
                            <CollapsibleTrigger className="flex min-w-0 flex-1 items-start gap-2 rounded-md outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50">
                                {heading}
                                <ChevronDownIcon
                                    className={cn(
                                        'mt-0.5 size-4 shrink-0 text-muted-foreground transition-transform motion-reduce:transition-none',
                                        open && 'rotate-180',
                                    )}
                                    aria-hidden
                                />
                                <span className="sr-only">{open ? 'Collapse' : 'Expand'}</span>
                            </CollapsibleTrigger>
                        ) : (
                            heading
                        )}
                    </div>
                )}
                <CollapsibleContent>
                    <div className="p-5 sm:p-6">
                        <Inner node={node} context={context} />
                    </div>
                </CollapsibleContent>
            </section>
        </Collapsible>
    );
}

function Fieldset({ node, context }: { node: LayoutNode; context: Context }) {
    return (
        <fieldset className="min-w-0 rounded-lg border p-4">
            {node.heading && <legend className="px-2 text-sm font-medium">{node.heading}</legend>}
            {node.description && <p className="mb-4 text-sm text-muted-foreground">{node.description}</p>}
            <Inner node={node} context={context} />
        </fieldset>
    );
}

function TabsNode({ node, context }: { node: LayoutNode; context: Context }) {
    const tabs = (node.tabs ?? []).map((tab, index) => ({
        ...tab,
        key: String(index),
        node: {
            type: 'grid',
            columns: tab.columns,
            children: tab.children,
        } as LayoutNode,
    }));
    const visible = tabs.filter(
        (tab) =>
            containerVisible(tab.visibleWhen, context.values) &&
            nodeFieldNames(tab.node).some((name) => context.shown.has(name)),
    );
    const [active, setActive] = useState(visible[0]?.key ?? '0');
    const failing = visible.find((tab) => hasError(tab.node, context))?.key;
    const current = visible.some((tab) => tab.key === active) ? active : (visible[0]?.key ?? '0');
    // Show the first tab with an error, since the user cannot fix what they cannot see.
    useEffect(() => {
        if (failing !== undefined && !visible.some((tab) => tab.key === active && hasError(tab.node, context))) {
            setActive(failing);
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [failing, context.errors]);

    return (
        <Tabs value={current} onValueChange={setActive} className="gap-0 rounded-xl border bg-card shadow-xs">
            <TabsList variant="line" className="w-full justify-start overflow-x-auto rounded-none border-b px-3">
                {visible.map((tab) => (
                    <TabsTrigger key={tab.key} value={tab.key} className="flex-none">
                        {tab.icon && <Icon name={tab.icon} />}
                        {tab.label}
                        {hasError(tab.node, context) && (
                            <span className="size-1.5 rounded-full bg-destructive" role="img" aria-label="has errors" />
                        )}
                    </TabsTrigger>
                ))}
            </TabsList>
            {visible.map((tab) => (
                <TabsContent key={tab.key} value={tab.key} className="p-5 sm:p-6">
                    <Inner node={tab.node} context={context} />
                </TabsContent>
            ))}
        </Tabs>
    );
}

function WizardNode({ node, context }: { node: LayoutNode; context: Context }) {
    const { wizard } = context;
    if (!wizard)
        return <Grid nodes={node.steps?.flatMap((step) => step.children) ?? []} columns={1} context={context} />;
    return (
        <Wizard
            node={node}
            values={context.values}
            errors={context.errors}
            shown={context.shown}
            host={wizard}
            renderStep={(step) => <Inner node={step} context={context} />}
        />
    );
}

export { Grid as LayoutGrid };
