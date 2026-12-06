import type { Column, Field, Row, Widget } from '@laravel-admin/core';
import { createRegistry } from '@laravel-admin/core';
import type { ComponentType } from 'react';
import BadgeColumn from './components/table/columns/BadgeColumn';
import BadgesColumn from './components/table/columns/BadgesColumn';
import BooleanColumn from './components/table/columns/BooleanColumn';
import CheckboxColumn from './components/table/columns/CheckboxColumn';
import ColorColumn from './components/table/columns/ColorColumn';
import JsonColumn from './components/table/columns/JsonColumn';
import IconColumn from './components/table/columns/IconColumn';
import ImageColumn from './components/table/columns/ImageColumn';
import SelectColumn from './components/table/columns/SelectColumn';
import TextInputColumn from './components/table/columns/TextInputColumn';
import ToggleColumn from './components/table/columns/ToggleColumn';
import DateColumn from './components/table/columns/DateColumn';
import TextColumn from './components/table/columns/TextColumn';
import Checkbox from './components/form/fields/Checkbox';
import CheckboxList from './components/form/fields/CheckboxList';
import Hidden from './components/form/fields/Hidden';
import KeyValue from './components/form/fields/KeyValue';
import NumberInput from './components/form/fields/NumberInput';
import Placeholder from './components/form/fields/Placeholder';
import Radio from './components/form/fields/Radio';
import Repeater from './components/form/fields/Repeater';
import TagsInput from './components/form/fields/TagsInput';
import Toggle from './components/form/fields/Toggle';
import ToggleButtons from './components/form/fields/ToggleButtons';
import Textarea from './components/form/fields/Textarea';
import TextInput from './components/form/fields/TextInput';
import { lazyComponent, lazyField, WidgetSkeleton } from './components/lazy';
import StatWidget from './components/widgets/StatWidget';
import TableWidget from './components/widgets/TableWidget';
import WidgetError from './components/widgets/WidgetError';

export interface FieldComponentProps {
    field: Field;
    value: unknown;
    error?: string;
    onChange: (value: unknown) => void;
    /** The user left the control; live fields that validate on blur ask the server then. */
    onBlur?: () => void;
    /** Disabled by a condition or by the server. */
    disabled?: boolean;
    /** The server is checking the field's value. */
    pending?: boolean;
    /** The form's current values, for fields whose options depend on other fields. */
    values?: Record<string, unknown>;
    /** Every error of the form by path, for fields that hold items (`items.0.name`). */
    errors?: Record<string, string | undefined>;
}

export interface ColumnComponentProps {
    column: Column;
    value: unknown;
    row: Row;
}

export interface WidgetComponentProps {
    widget: Widget;
}

const lazyDate = lazyField(() => import('./components/form/fields/DateInput'));
const lazyUpload = lazyField(() => import('./components/form/fields/FileUpload'));

export const fields = createRegistry<ComponentType<FieldComponentProps>>('field');
export const columns = createRegistry<ComponentType<ColumnComponentProps>>('column');

fields.register('text', TextInput);
columns.register('text', TextColumn);
fields.register('textarea', Textarea);
fields.register(
    'select',
    lazyField(() => import('./components/form/fields/Select')),
);
fields.register(
    'multiselect',
    lazyField(() => import('./components/form/fields/MultiSelect')),
);
fields.register('checkbox', Checkbox);
fields.register('toggle', Toggle);
fields.register('radio', Radio);
fields.register('checkbox-list', CheckboxList);
fields.register('toggle-buttons', ToggleButtons);
fields.register('number', NumberInput);
fields.register('date', lazyDate);
fields.register('datetime', lazyDate);
fields.register('time', lazyDate);
fields.register(
    'color',
    lazyField(() => import('./components/form/fields/ColorPicker')),
);
fields.register('tags', TagsInput);
fields.register('file-upload', lazyUpload);
fields.register('image-upload', lazyUpload);
fields.register(
    'rich-editor',
    lazyField(() => import('./components/form/fields/RichEditor')),
);
fields.register(
    'markdown-editor',
    lazyField(() => import('./components/form/fields/MarkdownEditor')),
);
fields.register('key-value', KeyValue);
fields.register('repeater', Repeater);
fields.register('hidden', Hidden);
fields.register('placeholder', Placeholder);
columns.register('badge', BadgeColumn);
columns.register('badges', BadgesColumn);
columns.register('boolean', BooleanColumn);
columns.register('date', DateColumn);
columns.register('toggle', ToggleColumn);
columns.register('checkbox', CheckboxColumn);
columns.register('select', SelectColumn);
columns.register('text-input', TextInputColumn);
columns.register('icon', IconColumn);
columns.register('image', ImageColumn);
columns.register('color', ColorColumn);
columns.register('json', JsonColumn);

export const widgets = createRegistry<ComponentType<WidgetComponentProps>>('widget');

export interface HookComponentProps {
    slot: string;
    props?: unknown;
}

export const hooks = createRegistry<ComponentType<HookComponentProps>>('render hook');

widgets.register('stat', StatWidget);
widgets.register(
    'chart',
    lazyComponent(() => import('./components/widgets/ChartWidget'), WidgetSkeleton),
);
widgets.register('table', TableWidget);
widgets.register('widget-error', WidgetError);
