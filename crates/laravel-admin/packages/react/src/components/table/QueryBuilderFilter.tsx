import type { QueryField, QueryGroup, QueryNode, TableFilter } from '@laravel-admin/core';
import {
    addNode,
    countConstraints,
    describeQuery,
    emptyQuery,
    isGroup,
    newConstraint,
    parseQuery,
    removeNode,
    replaceNode,
    serializeQuery,
    setOp,
    t,
    withOperator,
} from '@laravel-admin/core';
import { ListFilter, Plus, X } from 'lucide-react';
import { useState } from 'react';
import { cn } from '../../lib/utils';
import Button from '../Button';
import { Input } from '../ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '../ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '../ui/select';
import { ToggleGroup, ToggleGroupItem } from '../ui/toggle-group';

interface QueryBuilderFilterProps {
    filter: TableFilter;
    onChange: (value: string | null) => void;
}

/** Nested AND/OR groups of typed constraints, edited in a popover and applied together. */
export default function QueryBuilderFilter({ filter, onChange }: QueryBuilderFilterProps) {
    const fields = filter.config?.fields ?? [];
    const maxDepth = filter.config?.maxDepth ?? 4;
    const committed = parseQuery(filter.value);
    const [draft, setDraft] = useState<QueryGroup>(committed);
    const [open, setOpen] = useState(false);
    const count = countConstraints(committed);
    const summary = describeQuery(committed, fields);
    const next = serializeQuery(draft, fields);

    function apply() {
        onChange(next);
        setOpen(false);
    }

    return (
        <Popover
            open={open}
            onOpenChange={(opening) => {
                setOpen(opening);
                if (opening) setDraft(committed.items.length === 0 ? withFirstRow(emptyQuery, fields) : committed);
            }}
        >
            <PopoverTrigger asChild>
                <Button
                    variant="secondary"
                    aria-label={count > 0 ? `${filter.label}: ${summary}` : filter.label}
                    className={cn(
                        'max-w-72 bg-card',
                        count === 0 ? 'font-normal text-muted-foreground' : 'border-foreground/30 font-medium',
                    )}
                >
                    <ListFilter aria-hidden />
                    <span className="truncate">{count > 0 ? summary : filter.label}</span>
                </Button>
            </PopoverTrigger>
            <PopoverContent
                align="start"
                className="flex max-h-[min(36rem,var(--radix-popover-content-available-height))] w-[min(44rem,calc(100vw-2rem))] flex-col gap-3 overflow-y-auto p-3 sm:p-4"
            >
                <div className="flex flex-col gap-0.5">
                    <p className="font-medium">{filter.label}</p>
                    <p className="text-sm text-muted-foreground">{t('filter.query_help')}</p>
                </div>
                <GroupEditor
                    root={draft}
                    group={draft}
                    path={[]}
                    fields={fields}
                    maxDepth={maxDepth}
                    onChange={setDraft}
                />
                <div className="flex items-center justify-between gap-2 border-t pt-3">
                    <Button
                        variant="ghost"
                        className="text-muted-foreground"
                        disabled={count === 0 && next === null}
                        onClick={() => {
                            onChange(null);
                            setOpen(false);
                        }}
                    >
                        <X aria-hidden /> {t('table.clear')}
                    </Button>
                    <Button onClick={apply} disabled={next === null && count === 0}>
                        {t('common.apply')}
                    </Button>
                </div>
            </PopoverContent>
        </Popover>
    );
}

function withFirstRow(group: QueryGroup, fields: QueryField[]): QueryGroup {
    return fields[0] ? addNode(group, [], newConstraint(fields[0])) : group;
}

interface GroupEditorProps {
    root: QueryGroup;
    group: QueryGroup;
    path: readonly number[];
    fields: QueryField[];
    maxDepth: number;
    onChange: (root: QueryGroup) => void;
}

function GroupEditor({ root, group, path, fields, maxDepth, onChange }: GroupEditorProps) {
    const nested = path.length > 0;
    const canNest = path.length + 1 < maxDepth;

    return (
        <div className={cn('flex flex-col gap-2', nested && 'rounded-lg border bg-muted/30 p-2 sm:p-3')}>
            <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-sm">
                    <span className="text-muted-foreground">{t('filter.match')}</span>
                    <ToggleGroup
                        type="single"
                        variant="outline"
                        size="sm"
                        value={group.op}
                        aria-label={t('filter.combine')}
                        onValueChange={(op) => op && onChange(setOp(root, path, op === 'or' ? 'or' : 'and'))}
                    >
                        <ToggleGroupItem value="and">{t('filter.all')}</ToggleGroupItem>
                        <ToggleGroupItem value="or">{t('filter.any')}</ToggleGroupItem>
                    </ToggleGroup>
                </div>
                {nested && (
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        aria-label={t('filter.remove_group')}
                        onClick={() => onChange(removeNode(root, path))}
                    >
                        <X aria-hidden />
                    </Button>
                )}
            </div>
            {group.items.length === 0 && (
                <p className="rounded-md border border-dashed px-3 py-4 text-center text-sm text-muted-foreground">
                    {t('filter.no_conditions')}
                </p>
            )}
            {group.items.map((item, index) => {
                const at = [...path, index];
                return isGroup(item) ? (
                    <GroupEditor
                        key={index}
                        root={root}
                        group={item}
                        path={at}
                        fields={fields}
                        maxDepth={maxDepth}
                        onChange={onChange}
                    />
                ) : (
                    <ConstraintRow
                        key={index}
                        constraint={item}
                        fields={fields}
                        onChange={(replacement) => onChange(replaceNode(root, at, replacement))}
                        onRemove={() => onChange(removeNode(root, at))}
                    />
                );
            })}
            <div className="flex flex-wrap gap-2">
                <Button
                    variant="secondary"
                    size="sm"
                    disabled={fields.length === 0}
                    onClick={() => fields[0] && onChange(addNode(root, path, newConstraint(fields[0])))}
                >
                    <Plus aria-hidden /> {t('filter.condition')}
                </Button>
                {canNest && (
                    <Button
                        variant="ghost"
                        size="sm"
                        disabled={fields.length === 0}
                        onClick={() => onChange(addNode(root, path, withFirstRow({ op: 'or', items: [] }, fields)))}
                    >
                        <Plus aria-hidden /> {t('filter.group')}
                    </Button>
                )}
            </div>
        </div>
    );
}

interface ConstraintRowProps {
    constraint: Exclude<QueryNode, QueryGroup>;
    fields: QueryField[];
    onChange: (constraint: Exclude<QueryNode, QueryGroup>) => void;
    onRemove: () => void;
}

function ConstraintRow({ constraint, fields, onChange, onRemove }: ConstraintRowProps) {
    const field = fields.find((candidate) => candidate.name === constraint.field) ?? fields[0];
    const operator = field?.operators.find((candidate) => candidate.value === constraint.operator);
    if (!field) return null;

    return (
        <div className="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,1.2fr)_auto]">
            <div className="col-start-1 row-start-1">
                <Select
                    value={field.name}
                    onValueChange={(name) => {
                        const replacement = fields.find((candidate) => candidate.name === name);
                        if (replacement) onChange(newConstraint(replacement));
                    }}
                >
                    <SelectTrigger aria-label={t('filter.field')} className="w-full bg-card">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        {fields.map((candidate) => (
                            <SelectItem key={candidate.name} value={candidate.name}>
                                {candidate.label}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            </div>
            <div className="col-span-2 sm:col-span-1 sm:col-start-2 sm:row-start-1">
                <Select
                    value={constraint.operator}
                    onValueChange={(value) => onChange(withOperator(constraint, field, value))}
                >
                    <SelectTrigger aria-label={t('filter.operator')} className="w-full bg-card">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        {field.operators.map((candidate) => (
                            <SelectItem key={candidate.value} value={candidate.value}>
                                {candidate.label}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            </div>
            {operator?.takesValue && (
                <div className="col-span-2 sm:col-span-1 sm:col-start-3 sm:row-start-1">
                    <ValueInput
                        field={field}
                        value={constraint.value}
                        onChange={(value) => onChange({ ...constraint, value })}
                    />
                </div>
            )}
            <Button
                variant="ghost"
                size="icon-sm"
                aria-label={t('filter.remove_condition')}
                className="col-start-2 row-start-1 sm:col-start-4"
                onClick={onRemove}
            >
                <X aria-hidden />
            </Button>
        </div>
    );
}

function ValueInput({
    field,
    value,
    onChange,
}: {
    field: QueryField;
    value: string | number | null | undefined;
    onChange: (value: string) => void;
}) {
    if (field.type === 'select') {
        return (
            <Select value={String(value ?? '')} onValueChange={onChange}>
                <SelectTrigger aria-label={t('filter.value')} className="w-full bg-card">
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    {(field.options ?? []).map((option) => (
                        <SelectItem key={String(option.value)} value={String(option.value)}>
                            {option.label}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
        );
    }
    return (
        <Input
            aria-label={t('filter.value')}
            type={field.type === 'number' ? 'number' : field.type === 'date' ? 'date' : 'text'}
            inputMode={field.type === 'number' ? 'decimal' : undefined}
            step={field.type === 'number' ? 'any' : undefined}
            value={String(value ?? '')}
            placeholder={field.type === 'text' ? t('filter.value') : undefined}
            onChange={(event) => onChange(event.target.value)}
            className="bg-card"
        />
    );
}
