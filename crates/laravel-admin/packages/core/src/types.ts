import type { AssistantShared } from './assistant/assistant';
import type { LiveShared, PageLive } from './live';
import type { Widget, WidgetSlot } from './widgets';

export interface NavigationItem {
    label: string;
    url: string;
    active: boolean;
    /** A name from the renderer's icon registry. */
    icon?: string | null;
    badge?: string | null;
    children?: NavigationItem[];
}

export interface NavigationGroup {
    /** Null for the unlabelled group at the top. */
    label: string | null;
    items: NavigationItem[];
}

export interface Breadcrumb {
    label: string;
    /** Null for the current page. */
    url: string | null;
}

export interface AdminUser {
    name: string;
    email?: string | null;
    logoutUrl?: string | null;
    profileUrl?: string | null;
}

export type NotificationStatus = 'success' | 'info' | 'warning' | 'danger';

export interface AdminNotificationAction {
    label: string;
    url: string;
    /** Marks a stored notification as read when the button is used. */
    markAsRead?: boolean;
    newTab?: boolean;
}

/** A notification as the server flashes it (`flash.notifications`) or stores it. */
export interface AdminNotification {
    title: string;
    body?: string;
    status?: NotificationStatus;
    /** An icon name of the icon registry; without it the status picks one. */
    icon?: string;
    /** Milliseconds a toast stays; stored notifications ignore it. */
    duration?: number;
    /** A toast that stays until it is dismissed. */
    persistent?: boolean;
    actions?: AdminNotificationAction[];
}

/** A notification of the database inbox. */
export interface StoredNotification extends AdminNotification {
    id: number;
    /** ISO 8601 timestamp; null while unread. */
    readAt: string | null;
    createdAt: string;
}

/** One page of the inbox, `GET {url}?before={id}`; the writes answer `{ unread }`. */
export interface NotificationsPage {
    data: StoredNotification[];
    hasMore: boolean;
    unread: number;
}

/** The shared `admin.notifications` prop of a panel with database notifications. */
export interface NotificationsShared {
    /** The inbox endpoint. */
    url: string;
    unread: number;
    /** Milliseconds between polls; null when polling is off. */
    pollInterval: number | null;
    broadcast?: NotificationsBroadcast | null;
}

export interface NotificationsBroadcast {
    key: string;
    endpoint: string;
    authEndpoint: string;
    channel: string;
}

/** A tenant as the switcher lists it. */
export interface AdminTenantSummary {
    /** The tenant's key. */
    key: string | number;
    /** What the tenant is called in URLs. */
    slug: string;
    name: string;
    avatar: string | null;
    /** The tenant's dashboard. */
    url: string;
}

/** The shared `admin.tenant` prop of a panel with tenants. */
export interface AdminTenant {
    /** Null between tenants, such as on the registration page. */
    current: AdminTenantSummary | null;
    /** The tenants the user may switch to. */
    tenants: AdminTenantSummary[];
    /** The "New team" page; null when the panel has none. */
    registrationUrl: string | null;
    /** The current tenant's settings page; null when the panel has none. */
    profileUrl: string | null;
}

export interface AdminHook {
    component: string;
    props?: unknown;
}

export interface AdminExtensions {
    /** Components plugins fill into named slots such as `topbar.end`, by the key they registered in `hooks`. */
    hooks: Record<string, AdminHook[]>;
    assets: { scripts: string[]; styles: string[] };
    plugins: string[];
}

export interface AdminShared {
    /** The panel's id, unique among the panels of the application. */
    id?: string;
    name: string;
    path: string;
    extensions?: AdminExtensions;
    navigation: NavigationGroup[] | NavigationItem[];
    user?: AdminUser | null;
    /** Null or missing when the panel has no database notifications or no signed-in user. */
    notifications?: NotificationsShared | null;
    /** Null or missing when the panel has no tenants. */
    tenant?: AdminTenant | null;
    /** Where upload fields send each file: `POST` receives it, `DELETE` discards a token. */
    uploadUrl?: string;
    /** Where the command palette asks for results across resources: `GET ?q=term`. */
    searchUrl?: string;
    /** The panel's default time zone: an IANA name, `browser`, or missing for UTC. */
    timezone?: string | null;
    /** The active locale and its text direction. */
    locale?: string;
    dir?: 'ltr' | 'rtl';
    /** The locales the user may switch between; empty or one entry hides the switcher. */
    locales?: AdminLocale[];
    /** `POST` here with `locale` to switch and remember the user's locale. */
    localeUrl?: string;
    theme?: AdminTheme;
    ai?: AssistantShared | null;
    live?: LiveShared | null;
}

export interface AdminLocale {
    code: string;
    label: string;
    dir: 'ltr' | 'rtl';
}

/** Per-panel theming the server sends: `css` is a ready stylesheet of CSS variables, so no rebuild is needed. */
export interface AdminTheme {
    css: string;
    fontUrl?: string | null;
    darkMode: 'auto' | 'light' | 'dark';
    darkModeToggle: boolean;
    logo?: string | null;
    logoDark?: string | null;
    favicon?: string | null;
}

export interface ResourceMeta {
    slug: string;
    label: string;
    pluralLabel: string;
    indexUrl: string;
    /** Null when the user may not create records. */
    createUrl: string | null;
}

export interface Column {
    type: string;
    name: string;
    label: string;
    sortable: boolean;
    props: Record<string, unknown>;
    /** The user may show or hide the column from the table's "Columns" menu. */
    toggleable?: boolean;
    /** Hidden until the user shows it. */
    hiddenByDefault?: boolean;
    /** The cell saves the record in place, through `${actionsUrl}/column:${name}`. */
    editable?: boolean;
    /** What the column's footer cell shows, when the table summarizes it. */
    summary?: SummaryKind;
}

export type SummaryKind = 'sum' | 'average' | 'min' | 'max' | 'count';

/** What a row adds to one of its cells. */
export interface CellMeta {
    /** An editable cell the user may not change. */
    disabled?: boolean;
    /** A line under the value. */
    description?: string;
    /** Makes the value a link. */
    url?: string;
}

export interface Field {
    type: string;
    name: string;
    label: string;
    required: boolean;
    placeholder: string | null;
    helperText: string | null;
    /** The initial value when the form has no value for the field. */
    default?: unknown;
    props: Record<string, unknown>;
    /** Shows the field only while the condition holds; the server enforces the same condition. */
    visibleWhen?: Condition;
    /** Disables the field while the condition holds. */
    disabledWhen?: Condition;
    /** Requires the field while the condition holds. */
    requiredWhen?: Condition;
    /** Present when changes to the field are sent to the form's `stateUrl`. */
    live?: LiveMode;
    /** Hidden by the server, for what a condition cannot express. */
    hidden?: boolean;
    /** Disabled by the server. */
    disabled?: boolean;
    /** How many columns of the form's grid the field takes. */
    columnSpan?: number | 'full';
    /** The fields of each item of a repeater. */
    schema?: FormSchema;
}

/** When a field asks the server about its changes. */
export interface LiveMode {
    /** `change` asks as the value changes, `blur` when the user leaves the field. */
    on: 'change' | 'blur';
    /** Milliseconds to wait after the last change; unset uses the control's default. */
    debounce?: number;
    /** Whether the server validates the field's rules on this trigger. */
    validate: boolean;
}

export type ConditionValue = string | number | boolean | null;

/** A serializable expression over a form's values, evaluated by `evaluateCondition` and by the server. */
export type Condition =
    | { op: 'eq' | 'ne' | 'gt' | 'gte' | 'lt' | 'lte' | 'contains'; field: string; value: ConditionValue }
    | { op: 'in'; field: string; values: ConditionValue[] }
    | { op: 'filled' | 'blank'; field: string }
    | { op: 'and' | 'or'; conditions: Condition[] }
    | { op: 'not'; condition: Condition };

export interface Row {
    key: string;
    values: Record<string, unknown>;
    /** Link target for the row (e.g. its edit page), or null when the row has none. */
    url: string | null;
    /** The row actions visible for this row, in table order; link actions carry their URL. */
    actions: RowAction[];
    /** The names of the bulk actions that are visible and authorized for this row. */
    bulkActions: string[];
    /** The group the row belongs to, when the table is grouped. */
    group?: string;
    /** What the row adds to its cells, by column name. */
    meta?: Record<string, CellMeta>;
    trashed?: boolean;
}

/** What "select all matching" sends instead of keys: the search and filters the table shows. */
export interface MatchingQuery {
    search?: string;
    filters: Record<string, string>;
    /** The slug of the preset view the table shows. */
    view?: string;
}

export interface RowAction {
    name: string;
    url: string | null;
    /** The values the action's form opens with for this row; only actions with a form have them. */
    values?: Record<string, unknown>;
}

export interface ActionConfirmation {
    heading: string;
    description: string | null;
    confirmLabel: string;
}

/** A table action as the schema describes it; which rows show it is in `Row.actions`. */
export interface TableAction {
    name: string;
    label: string;
    /** One of `actionIcons`; other names render no icon. */
    icon: string | null;
    /** True when tables show only the icon, with the label as tooltip. */
    iconOnly: boolean;
    color: BadgeColor;
    /** Present when the action asks before running. */
    confirmation: ActionConfirmation | null;
    /** Present when the action collects input in its dialog. */
    form: FormSchema | null;
    /** True for links: row links get their URL from `Row.actions`, header links from `url`. */
    link: boolean;
    url: string | null;
}

export interface FieldOption {
    value: string | number;
    label: string;
}

export type BadgeColor = 'gray' | 'green' | 'yellow' | 'red' | 'blue';

export interface DatePreset {
    value: string;
    label: string;
}

export interface QueryOperator {
    value: string;
    label: string;
    takesValue: boolean;
}

export interface QueryField {
    name: string;
    label: string;
    type: 'text' | 'number' | 'date' | 'boolean' | 'select' | 'exists';
    operators: QueryOperator[];
    options?: FieldOption[];
}

export interface TableFilter {
    type: 'select' | 'date_range' | 'query';
    /** Date presets of a `date_range` filter, or the fields of a `query` filter. */
    config?: { presets?: DatePreset[]; fields?: QueryField[]; maxDepth?: number };
    name: string;
    label: string;
    /** Every option, or for a searchable filter only the applied one. */
    options: FieldOption[];
    value: string | null;
    /** True when the filter fetches its options from `optionsUrl` as the user types. */
    searchable: boolean;
    optionsUrl: string | null;
}

export interface TableSort {
    column: string;
    direction: 'asc' | 'desc';
}

/** Query parameter names the server reads for this table (may be prefixed). */
export interface TableParams {
    search: string;
    sort: string;
    filters: string;
    page: string;
    /** The cursor parameter of a cursor-paginated table. */
    cursor: string;
    group: string;
    view: string;
}

export interface GroupOption {
    value: string;
    label: string;
}

/** One group of the page: its size across all pages, and its summary row. */
export interface TableGroup {
    key: string;
    value: unknown;
    count: number;
    summary?: Record<string, unknown>;
}

export interface TableGrouping {
    param: string;
    options: GroupOption[];
    active: string | null;
    column: string | null;
    groups: TableGroup[];
}

export interface TableSummaries {
    page: Record<string, unknown>;
    total: Record<string, unknown>;
}

export interface TableReorder {
    column: string;
    /** The rows are in the reorder column's order, so dragging them means something. */
    enabled: boolean;
    url: string | null;
}

/** A view of the table the user saved: the query it applies, and the columns it hides. */
export interface ViewState {
    search: string | null;
    sort: string | null;
    group: string | null;
    filters: Record<string, string>;
    hidden: string[];
}

export interface SavedView {
    id: number;
    name: string;
    state: ViewState;
    default: boolean;
}

export interface TableViews {
    param: string;
    /** The columns the user's default view hides, sent when that view was applied by opening the table. */
    hidden?: string[];
    presets: { slug: string; label: string }[];
    active: string | null;
    saved: SavedView[];
    /** The user may save views: the panel has saved views and knows who they are. */
    savable: boolean;
}

export interface TableData {
    columns: Column[];
    filters: TableFilter[];
    searchable: boolean;
    search: string | null;
    sort: TableSort | null;
    params: TableParams;
    rows: TableRows;
    actions: TableAction[];
    bulkActions: TableAction[];
    headerActions: TableAction[];
    /** Actions are posted to `${actionsUrl}/${name}`; null when the table has no endpoint. */
    actionsUrl: string | null;
    grouping?: TableGrouping;
    summaries?: TableSummaries;
    reorder?: TableReorder;
    views?: TableViews;
}

export interface PaginatorLink {
    url: string | null;
    label: string;
    page?: number;
    active: boolean;
}

/** The rows of a table: numbered pages by default, or a cursor page with no totals. */
export type TableRows = Paginator<Row> | CursorPaginator<Row>;

/** The page of a table that uses `cursor_paginate`: Previous and Next links only. */
export interface CursorPaginator<T> {
    mode: 'cursor';
    data: T[];
    perPage: number;
    /** Opaque cursors; null at the last / first page. */
    nextCursor: string | null;
    prevCursor: string | null;
    /** The current URL with the cursor of the next / previous page. */
    nextUrl: string | null;
    prevUrl: string | null;
}

export interface Paginator<T> {
    current_page: number;
    data: T[];
    from: number | null;
    to: number | null;
    total: number;
    per_page: number;
    last_page: number;
    prev_page_url: string | null;
    next_page_url: string | null;
    links: PaginatorLink[];
    path: string;
    first_page_url: string;
    last_page_url: string;
}

/** A node of a form's layout: a field by name, or a component that arranges others. */
export interface LayoutNode {
    type: 'field' | 'section' | 'grid' | 'fieldset' | 'tabs' | 'wizard';
    /** The field's name, for `type: 'field'`. */
    name?: string;
    heading?: string;
    description?: string;
    icon?: string;
    /** The grid inside, on a wide screen. */
    columns?: number;
    collapsible?: boolean;
    collapsed?: boolean;
    columnSpan?: number | 'full';
    visibleWhen?: Condition;
    children?: LayoutNode[];
    tabs?: LayoutTab[];
    steps?: LayoutStep[];
    skippable?: boolean;
    startOn?: number;
    queryParam?: string;
}

export interface LayoutStep {
    key: string;
    label: string;
    description?: string;
    icon?: string;
    columns?: number;
    visibleWhen?: Condition;
    children: LayoutNode[];
}

export interface CreateOptionConfig {
    url: string;
    label: string;
    form: FormSchema;
}

export interface LayoutTab {
    label: string;
    icon?: string;
    columns?: number;
    visibleWhen?: Condition;
    children: LayoutNode[];
}

export interface FormSchema {
    fields: Field[];
    /** How the fields are arranged; without it they follow one another. */
    layout?: LayoutNode[];
    /** The columns of the form's grid on a wide screen; one on a phone. */
    columns?: number;
    /** Where live fields post `LiveRequest` bodies; without it live fields stay in the browser. */
    stateUrl?: string | null;
}

export interface TableSchema {
    columns: Column[];
}

export interface FormAction {
    url: string;
    method: 'post' | 'put';
}

export interface AccessTokensProps extends PageChrome {
    admin: AdminShared;
    title: string;
    table: TableData;
    form: FormSchema;
    values: Record<string, unknown>;
    action: FormAction;
}

export interface ActivityProps extends PageChrome {
    admin: AdminShared;
    title: string;
    table: TableData;
}

export interface DashboardProps {
    admin: AdminShared;
    title: string;
    /** Deferred: undefined until the client has fetched it. */
    widgets?: Widget[];
    /** The dashboard's widgets in order; each is a deferred prop named by `prop`. */
    widgetSlots?: WidgetSlot[];
    dashboardFilters?: TableFilter[];
    resources: { label: string; url: string; count: number }[];
}

/** Props every admin page can carry next to `admin`. */
export interface PageChrome {
    live?: PageLive | null;
    /** The trail to the page; the last item is the page itself and has no URL. */
    breadcrumbs?: Breadcrumb[];
    /** Tabs between the pages of one record (view, edit, custom pages, nested resources). */
    subNavigation?: NavigationItem[];
}

export interface IndexProps extends PageChrome {
    admin: AdminShared;
    title: string;
    /** Deferred header widgets; undefined until fetched, and never sent when the resource has none. */
    widgets?: Widget[];
    resource: ResourceMeta;
    table: TableData;
}

export interface CreateProps extends PageChrome {
    admin: AdminShared;
    resource: ResourceMeta;
    form: FormSchema;
    values: Record<string, unknown>;
    action: FormAction;
}

/** A related resource's table on the parent's edit page; its query parameters are prefixed with `name`. */
export interface RelationData {
    name: string;
    label: string;
    table: TableData;
    /** Create page of the related resource with the foreign key prefilled; null when not allowed. */
    createUrl: string | null;
}

export interface TrashedState {
    deletedAt: string | null;
    key: string;
    actionsUrl: string;
    indexUrl: string;
    canRestore: boolean;
    canForceDelete: boolean;
}

export interface EditProps extends CreateProps {
    version?: string;
    /** Null when the user may not delete this record. */
    deleteUrl: string | null;
    trashed?: TrashedState | null;
    relations: RelationData[];
}

/** A record as a custom or view page receives it. */
export interface RecordMeta {
    key: string;
    title: string;
}

/** What an application's custom page of a resource receives besides its own props. */
export interface ResourcePageProps extends PageChrome {
    admin: AdminShared;
    title: string;
    resource: ResourceMeta;
    /** Only on record pages. */
    record?: RecordMeta;
}
