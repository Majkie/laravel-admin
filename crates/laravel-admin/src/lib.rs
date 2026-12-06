//! An admin panel for Laravel for Rust.
//!
//! Register an [`AdminServiceProvider`] with a [`Panel`], add [`Resource`]s and [`Page`]s, and the
//! panel serves Inertia pages for the `@laravel-admin/react` frontend.

mod access;
mod action;
mod ai;
mod auth;
pub mod console;
pub mod form;
mod global_search;
mod handlers;
mod i18n;
mod infolist;
mod live;
mod mcp;
mod notification;
mod page;
mod panel;
mod provider;
mod resource;
mod support;
pub mod table;
pub mod tenancy;
mod uploads;
pub mod widget;

pub use access::{activity, tokens};
pub use i18n::timezone;

pub use action::export::{ExportAction, ExportBulkAction, ExportFormat, ExportJob};
pub use action::import::{ImportAction, ImportColumn, ImportJob};
pub use action::{
    Action, ActionContext, DeleteAction, DeleteBulkAction, EditAction, ForceDeleteAction, ForceDeleteBulkAction,
    RestoreAction, RestoreBulkAction, ViewAction,
};
pub use ai::{Ai, AiModel, AiProvider, Confirm, Effort};
pub use auth::Account;
pub use form::choice::{Choice, OptionsPage};
pub use form::condition::{Condition, FieldRef, field};
pub use form::{
    Checkbox, CheckboxList, ColorPicker, Component, DatePicker, DateTimePicker, EditorTool, Field, FieldNames,
    FieldPatch, Fieldset, FileUpload, Form, FormState, Grid, Hidden, ImageUpload, KeyValue, Live, LiveRequest,
    LiveResponse, LiveTrigger, MarkdownEditor, MultiSelect, NumberInput, Placeholder, Radio, Repeater, RichEditor,
    Section, Select, Span, Step, Tab, Tabs, TagsInput, TextInput, Textarea, TimePicker, Toggle, ToggleButtons,
    Validated, Visibility, Wizard, sanitize_html,
};
pub use global_search::GlobalSearch;
pub use i18n::lang::{direction, label, locale, trans, trans_choice, trans_with};
pub use infolist::{
    BooleanEntry, ColorEntry, IconEntry, ImageEntry, Infolist, KeyValueEntry, RepeatableEntry, TextEntry,
};
pub use live::{LiveOptions, LiveUpdates};
pub use mcp::{Mcp, McpContext, McpTool, Operation, ToolSchema};
pub use notification::{Notification, NotificationAction, NotificationStatus};
pub use page::Page;
pub use page::form::FormPage;
pub use panel::Panel;
pub use panel::navigation::{AdminUser, NavigationItem};
pub use panel::plugin::{Plugin, slots};
pub use panel::registry::Panels;
pub use panel::theme::{Color, Colors, DarkMode, Density, Radius};
pub use provider::AdminServiceProvider;
pub use resource::page::{CollectionPage, RecordPage};
pub use resource::relation::Relation;
pub use resource::{BoxFuture, Resource};
pub use table::inline::CellMeta;
pub use table::search::FullTextSearch;
pub use table::{
    BadgeColumn, BadgesColumn, BooleanColumn, CheckboxColumn, ColorColumn, Column, DateColumn, Filter, IconColumn,
    ImageColumn, SelectColumn, SelectFilter, Table, TableData, TextColumn, TextInputColumn, ToggleColumn,
};
pub use table::{DatePreset, DateRangeFilter, QueryBuilder, Summarize, TrashedFilter, ViewQuery};
pub use tenancy::{Ownership, Tenant, TenantQueryAudit};
pub use uploads::prune_uploads;
pub use widget::{
    Chart, DashboardFilter, DashboardFilters, Dataset, LazyWidget, Period, Stat, TableWidget, Trend, Widget,
    WidgetFilter, WidgetScope, Widgets,
};
