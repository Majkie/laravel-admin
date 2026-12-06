import type { Field, FormSchema, LayoutNode } from '@laravel-admin/core';
import {
    containerVisible,
    evaluateCondition,
    gridColumns,
    hasContainers,
    layoutNodes,
    nodeFieldNames,
    spanOf,
    t,
    valueAt,
} from '@laravel-admin/core';
import { ChevronDownIcon } from 'lucide-react';
import { useId, useMemo, useState, type CSSProperties } from 'react';
import { Icon } from '../../icons';
import { cn } from '../../lib/utils';
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '../ui/collapsible';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '../ui/tabs';
import { entries, Empty } from './entries';
import type { EntryProps } from './entries';

interface Scope {
    fields: Map<string, Field>;
    values: Record<string, unknown>;
    read: (name: string) => unknown;
}

export interface InfolistProps {
    schema: FormSchema;
    values: Record<string, unknown>;
}

const gridClasses = 'grid grid-cols-1 gap-x-6 gap-y-5 md:grid-cols-(--cols)';

function gridStyle(columns: number): CSSProperties {
    return { '--cols': `repeat(${columns}, minmax(0, 1fr))` } as CSSProperties;
}

function spanStyle(span: number): CSSProperties | undefined {
    return span > 1 ? ({ '--span': `span ${span} / span ${span}` } as CSSProperties) : undefined;
}

function scopeOf(schema: FormSchema, values: Record<string, unknown>, read: Scope['read']): Scope {
    return {
        fields: new Map(schema.fields.map((field) => [field.name, field])),
        values,
        read,
    };
}

function shown(name: string, scope: Scope): boolean {
    const field = scope.fields.get(name);
    return (
        field !== undefined && (field.visibleWhen === undefined || evaluateCondition(field.visibleWhen, scope.values))
    );
}

function nodeShown(node: LayoutNode, scope: Scope): boolean {
    if (node.type === 'field') return node.name !== undefined && shown(node.name, scope);
    return containerVisible(node.visibleWhen, scope.values) && nodeFieldNames(node).some((name) => shown(name, scope));
}

export default function Infolist({ schema, values }: InfolistProps) {
    const scope = useMemo(() => scopeOf(schema, values, (name) => values[name]), [schema, values]);
    const nodes = useMemo(() => layoutNodes(schema), [schema]);
    const columns = gridColumns(schema.columns);
    const grid = <Grid nodes={nodes} columns={columns} scope={scope} />;

    return hasContainers(nodes) ? (
        grid
    ) : (
        <div className="rounded-xl border bg-card p-5 text-card-foreground shadow-xs sm:p-6">{grid}</div>
    );
}

function Grid({ nodes, columns, scope }: { nodes: LayoutNode[]; columns: number; scope: Scope }) {
    return (
        <div className={gridClasses} style={gridStyle(columns)}>
            {nodes.map((node, index) => {
                if (!nodeShown(node, scope)) return null;
                const span = spanOf(node.columnSpan ?? (node.type === 'field' ? undefined : 'full'), columns);
                return (
                    <div
                        key={node.name ?? `${node.type}-${index}`}
                        className={cn('min-w-0', span > 1 && 'md:col-(--span)')}
                        style={spanStyle(span)}
                    >
                        <Node node={node} scope={scope} />
                    </div>
                );
            })}
        </div>
    );
}

function Node({ node, scope }: { node: LayoutNode; scope: Scope }) {
    switch (node.type) {
        case 'field':
            return <Entry name={node.name ?? ''} scope={scope} />;
        case 'section':
            return <Section node={node} scope={scope} />;
        case 'fieldset':
            return (
                <fieldset className="min-w-0 rounded-lg border p-4">
                    {node.heading && <legend className="px-2 text-sm font-medium">{node.heading}</legend>}
                    <Inner node={node} scope={scope} />
                </fieldset>
            );
        case 'tabs':
            return <TabsNode node={node} scope={scope} />;
        default:
            return <Inner node={node} scope={scope} />;
    }
}

function Inner({ node, scope }: { node: LayoutNode; scope: Scope }) {
    return <Grid nodes={node.children ?? []} columns={gridColumns(node.columns)} scope={scope} />;
}

function Entry({ name, scope }: { name: string; scope: Scope }) {
    const labelId = `${useId()}-label`;
    const field = scope.fields.get(name);
    if (!field || !entries.has(field.type)) return null;
    const Component = entries.get(field.type);

    return (
        <div role="group" aria-labelledby={labelId} className="flex flex-col gap-1">
            <div id={labelId} className="text-sm font-medium text-muted-foreground">
                {field.label}
            </div>
            <div className="min-w-0 text-sm break-words">
                <Component field={field} value={scope.read(name)} />
            </div>
            {field.helperText && <p className="text-xs text-muted-foreground">{field.helperText}</p>}
        </div>
    );
}

function Section({ node, scope }: { node: LayoutNode; scope: Scope }) {
    const id = useId();
    const [open, setOpen] = useState(node.collapsed !== true);

    return (
        <Collapsible open={node.collapsible ? open : true} onOpenChange={setOpen}>
            <section
                aria-labelledby={node.heading ? id : undefined}
                className="rounded-xl border bg-card text-card-foreground shadow-xs"
            >
                {node.heading && (
                    <div className="flex items-start gap-2 px-5 pt-5 sm:px-6 sm:pt-6">
                        {node.collapsible ? (
                            <CollapsibleTrigger className="flex min-w-0 flex-1 items-start gap-2 rounded-md text-start outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50">
                                <SectionHeading id={id} node={node} />
                                <ChevronDownIcon
                                    className={cn(
                                        'mt-0.5 size-4 shrink-0 text-muted-foreground transition-transform motion-reduce:transition-none',
                                        open && 'rotate-180',
                                    )}
                                    aria-hidden
                                />
                                <span className="sr-only">{open ? t('infolist.collapse') : t('infolist.expand')}</span>
                            </CollapsibleTrigger>
                        ) : (
                            <SectionHeading id={id} node={node} />
                        )}
                    </div>
                )}
                <CollapsibleContent>
                    <div className="p-5 sm:p-6">
                        <Inner node={node} scope={scope} />
                    </div>
                </CollapsibleContent>
            </section>
        </Collapsible>
    );
}

function SectionHeading({ id, node }: { id: string; node: LayoutNode }) {
    return (
        <div className="flex min-w-0 flex-1 items-center gap-2">
            {node.icon && <Icon name={node.icon} className="size-4 shrink-0 text-muted-foreground" />}
            <div className="min-w-0">
                <h2 id={id} className="text-base leading-tight font-semibold">
                    {node.heading}
                </h2>
                {node.description && <p className="mt-1 text-sm text-muted-foreground">{node.description}</p>}
            </div>
        </div>
    );
}

function TabsNode({ node, scope }: { node: LayoutNode; scope: Scope }) {
    const tabs = (node.tabs ?? [])
        .map((tab, index) => ({
            ...tab,
            key: String(index),
            node: {
                type: 'grid',
                columns: tab.columns,
                children: tab.children,
            } as LayoutNode,
        }))
        .filter(
            (tab) =>
                containerVisible(tab.visibleWhen, scope.values) &&
                nodeFieldNames(tab.node).some((name) => shown(name, scope)),
        );
    const [active, setActive] = useState(tabs[0]?.key ?? '0');
    const current = tabs.some((tab) => tab.key === active) ? active : (tabs[0]?.key ?? '0');

    return (
        <Tabs value={current} onValueChange={setActive} className="gap-0 rounded-xl border bg-card shadow-xs">
            <TabsList variant="line" className="w-full justify-start overflow-x-auto rounded-none border-b px-3">
                {tabs.map((tab) => (
                    <TabsTrigger key={tab.key} value={tab.key} className="flex-none">
                        {tab.icon && <Icon name={tab.icon} />}
                        {tab.label}
                    </TabsTrigger>
                ))}
            </TabsList>
            {tabs.map((tab) => (
                <TabsContent key={tab.key} value={tab.key} className="p-5 sm:p-6">
                    <Inner node={tab.node} scope={scope} />
                </TabsContent>
            ))}
        </Tabs>
    );
}

function RepeatableEntry({ field, value }: EntryProps) {
    const schema = field.props.itemSchema as FormSchema | undefined;
    const items = Array.isArray(value) ? (value as Record<string, unknown>[]) : [];
    if (!schema || items.length === 0) return <Empty text={field.placeholder} />;
    const columns = typeof field.props.columns === 'number' ? field.props.columns : 1;

    return (
        <ul className={gridClasses} style={gridStyle(columns)}>
            {items.map((item, index) => (
                <li key={index} className="rounded-lg border bg-muted/30 p-4">
                    <ItemInfolist schema={schema} item={item} />
                </li>
            ))}
        </ul>
    );
}

function ItemInfolist({ schema, item }: { schema: FormSchema; item: Record<string, unknown> }) {
    const scope = useMemo(() => scopeOf(schema, item, (name) => valueAt(item, name)), [schema, item]);
    const nodes = useMemo(() => layoutNodes(schema), [schema]);
    return <Grid nodes={nodes} columns={gridColumns(schema.columns)} scope={scope} />;
}

entries.register('repeatable-entry', RepeatableEntry);
