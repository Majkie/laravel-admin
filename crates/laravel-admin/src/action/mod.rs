//! Table actions: [`Action`] and the built-in [`EditAction`], [`DeleteAction`], and [`DeleteBulkAction`].
//!
//! An action is a button on each row, on the selected rows, or in the table header. It can link to a
//! URL, or run async code on the typed records after an optional confirmation or form. Actions work on
//! any table: add a route that calls [`Table::run_action`](crate::Table::run_action).
//!
//! ```ignore
//! Action::make("publish")
//!     .icon("check")
//!     .requires_confirmation()
//!     .visible(|post: &Post| post.status == "draft")
//!     .handle(|mut post: Post, _| async move {
//!         update!(post { status: "published" }).await?;
//!         Ok(())
//!     })
//!
//! # The current user
//!
//! `handle`, `handle_all` and `handle_header` take the handler without context. Their `_with` variants
//! pass an [`ActionContext`] as last argument, with the panel's [`AdminUser`], the request, and the tenant:
//!
//! ```ignore
//! Action::make("claim")
//!     .handle_with(|mut post: Post, _, cx| async move {
//!         let user = cx.user().await?.ok_or_else(|| laravel::abort(403))?;
//!         update!(post { claimed_by: user.name }).await?;
//!         Ok(())
//!     })
//! ```
//!
//! # Authorization
//!
//! [`Action::authorize`] checks each record with the request, so it can reach the signed-in user and the
//! framework's policies; [`Action::authorize_request`] decides for the whole action. A denied action is
//! left out of the table and answers 403 when run. Both are async and return boxed futures:
//!
//! ```ignore
//! Action::make("archive")
//!     .authorize(|request, post: &Post| Box::pin(request.can(PostPolicy::archive, post)))
//!     .handle(|post: Post, _| post.archive())
//! ```

use std::any::{Any, TypeId};
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use laravel::http::Request;
use laravel::model::Model;
use laravel::prelude::Redirect;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::form::Form;
use crate::form::state::FormState;
use crate::notification::{self, Notification};
use crate::panel::navigation::{AdminUser, UserLoader};
use crate::resource::BoxFuture;
use crate::support::text::humanize;
use crate::table::Column;

#[cfg(test)]
mod destructive_tests;
pub(crate) mod export;
pub(crate) mod import;
mod run;
mod trash_actions;

pub(crate) use run::{load, run};
pub use trash_actions::{ForceDeleteAction, ForceDeleteBulkAction, RestoreAction, RestoreBulkAction};

/// The most rows one bulk action may target in a single request.
const MAX_KEYS: usize = 500;

type Records = Box<dyn Any + Send>;
type Handler =
    Arc<dyn Fn(Records, Map<String, Value>, ActionContext) -> BoxFuture<'static, laravel::Result<()>> + Send + Sync>;
type HeaderHandler =
    Arc<dyn Fn(Map<String, Value>, ActionContext) -> BoxFuture<'static, laravel::Result<()>> + Send + Sync>;
type Predicate = Arc<dyn Fn(&dyn Any) -> bool + Send + Sync>;
type DeleteHook = Arc<dyn Fn(Map<String, Value>) -> BoxFuture<'static, laravel::Result<()>> + Send + Sync>;
type RecordCheck = Arc<dyn for<'a> Fn(&'a Request, &'a dyn Any) -> BoxFuture<'a, laravel::Result<bool>> + Send + Sync>;
type RequestCheck = Arc<dyn for<'a> Fn(&'a Request) -> BoxFuture<'a, laravel::Result<bool>> + Send + Sync>;
type Fill = Arc<dyn Fn(&dyn Any) -> Value + Send + Sync>;
type KeyUrl = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// What an action handler may ask about the request that runs it. See [`Action::handle_with`].
#[derive(Clone)]
pub struct ActionContext {
    request: Arc<Request>,
    loader: Option<UserLoader>,
    user: Arc<Mutex<Option<Option<AdminUser>>>>,
}

impl fmt::Debug for ActionContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ActionContext").finish_non_exhaustive()
    }
}

impl ActionContext {
    pub(crate) fn new(request: Arc<Request>) -> Self {
        let loader = request.extension::<PanelUser>().map(|user| user.0.clone());
        Self {
            request,
            loader,
            user: Arc::new(Mutex::new(None)),
        }
    }

    /// The request that runs the action, for the session, headers, and the framework's policies.
    #[must_use]
    pub fn request(&self) -> &Request {
        &self.request
    }

    /// The signed-in user as [`Panel::user`](crate::Panel::user) describes them; `None` for a guest or
    /// when the panel has no user loader. Loaded once per run.
    pub async fn user(&self) -> laravel::Result<Option<AdminUser>> {
        if let Some(user) = self.user.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Ok(user);
        }
        let user = match &self.loader {
            Some(loader) => loader(Arc::clone(&self.request)).await?,
            None => None,
        };
        *self.user.lock().unwrap_or_else(PoisonError::into_inner) = Some(user.clone());
        Ok(user)
    }

    /// The tenant of the request, when the panel is multitenant and `T` is its tenant model.
    #[must_use]
    pub fn tenant<T: crate::Tenant>(&self) -> Option<&T> {
        T::current(&self.request)
    }
}

#[derive(Clone)]
pub(crate) struct PanelUser(pub UserLoader);

#[derive(Clone)]
enum Behavior {
    /// A link, or an action without a handler (which does nothing when run).
    Nothing,
    Records(Handler),
    Header(HeaderHandler),
    Delete,
    Restore,
    ForceDelete,
    Export(Arc<export::Config>),
    Import(Arc<import::Import>),
}

#[derive(Clone)]
enum Link {
    None,
    Fixed(String),
    /// The URL of a row: from the closure, or else the table's `record_url`.
    Record(Option<KeyUrl>),
}

/// Where an action appears.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placement {
    Row,
    Bulk,
    Header,
}

/// The built-in actions, which a resource ties to its authorization hooks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Builtin {
    View,
    Edit,
    Delete,
    DeleteBulk,
    Restore,
    RestoreBulk,
    ForceDelete,
    ForceDeleteBulk,
    Export,
    ExportBulk,
    Import,
}

/// A table action. See the [module docs](self).
#[derive(Clone)]
pub struct Action {
    name: String,
    label: String,
    icon: Option<String>,
    icon_only: bool,
    color: String,
    confirm: bool,
    destructive: bool,
    heading: Option<String>,
    description: Option<String>,
    confirm_label: Option<String>,
    form: Option<Form>,
    link: Link,
    success_message: Option<String>,
    success_notification: Option<Notification>,
    behavior: Behavior,
    visible: Option<Predicate>,
    fill: Option<Fill>,
    checks: Vec<RecordCheck>,
    gates: Vec<RequestCheck>,
    builtin: Option<Builtin>,
    before_delete: Option<DeleteHook>,
    model: Option<TypeId>,
}

impl fmt::Debug for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Action")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Action {
    /// An action named `name`, the segment of its endpoint (`.../actions/{name}`); names are unique per table.
    pub fn make(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            label: humanize(&name),
            name,
            icon: None,
            icon_only: false,
            color: "gray".into(),
            confirm: false,
            destructive: false,
            heading: None,
            description: None,
            confirm_label: None,
            form: None,
            link: Link::None,
            success_message: None,
            success_notification: None,
            behavior: Behavior::Nothing,
            visible: None,
            fill: None,
            checks: Vec::new(),
            gates: Vec::new(),
            builtin: None,
            before_delete: None,
            model: None,
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// One of `pencil`, `trash`, `check`, `eye`, `plus`, `download`, `archive`, `send`, `star`, or
    /// `refresh`. Other names show no icon.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// Shows only the icon in tables, with the label as its tooltip and accessible name. Needs an [`icon`](Self::icon).
    /// The built-in view, edit and delete row actions are icon buttons by default.
    #[must_use]
    pub fn icon_button(mut self) -> Self {
        self.icon_only = true;
        self
    }

    /// Shows the label next to the icon, undoing [`icon_button`](Self::icon_button).
    #[must_use]
    pub fn labeled(mut self) -> Self {
        self.icon_only = false;
        self
    }

    /// `gray`, `green`, `yellow`, `red`, or `blue`, the names badges use. `red` styles the confirm button as destructive.
    #[must_use]
    pub fn color(mut self, color: impl Into<String>) -> Self {
        self.color = color.into();
        self
    }

    /// Marks the action as destructive: it asks for confirmation, and MCP offers it only where destructive actions are enabled.
    /// The colour has no part in it.
    #[must_use]
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self.confirm = true;
        self
    }

    /// Asks in a dialog before running.
    #[must_use]
    pub fn requires_confirmation(mut self) -> Self {
        self.confirm = true;
        self
    }

    /// The confirmation dialog's title. Defaults to the label.
    #[must_use]
    pub fn modal_heading(mut self, heading: impl Into<String>) -> Self {
        self.heading = Some(heading.into());
        self
    }

    #[must_use]
    pub fn modal_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The confirm button's text. Defaults to the label.
    #[must_use]
    pub fn confirm_label(mut self, label: impl Into<String>) -> Self {
        self.confirm_label = Some(label.into());
        self
    }

    /// Collects input in the dialog. The values are validated with the form's rules and passed to the handler.
    #[must_use]
    pub fn form(mut self, form: Form) -> Self {
        self.form = Some(form);
        self
    }

    /// Makes a plain link to `url`, such as a header action to a create page.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.link = Link::Fixed(url.into());
        self
    }

    /// Makes a row link to the URL built from the row's key, such as `|key| format!("/posts/{key}")`.
    #[must_use]
    pub fn record_url(mut self, url: impl Fn(&str) -> String + Send + Sync + 'static) -> Self {
        self.link = Link::Record(Some(Arc::new(url)));
        self
    }

    /// The toast shown after the action ran.
    #[must_use]
    pub fn success_message(mut self, message: impl Into<String>) -> Self {
        self.success_message = Some(message.into());
        self
    }

    /// The notification shown after the action ran, instead of a plain [`success_message`](Self::success_message).
    ///
    /// A handler may also send its own with [`Notification::send`], which replaces this one:
    /// `Notification::make().title("Published").body("3 posts went live.").success()`.
    #[must_use]
    pub fn success_notification(mut self, notification: Notification) -> Self {
        self.success_notification = Some(notification);
        self
    }

    /// Shows the action only on records for which `visible` holds, and refuses to run it on others.
    ///
    /// A bulk action runs on the selected records it is visible for and skips the others, which the
    /// toast reports ("2 of 5 skipped."); it answers 403 when there are none. Each row's `bulkActions`
    /// lists the bulk actions visible for it, so the table can tell which of the selected rows an action skips.
    #[must_use]
    pub fn visible<M: Model, F: Fn(&M) -> bool + Send + Sync + 'static>(mut self, visible: F) -> Self {
        self.bind::<M>();
        let previous = self.visible.take();
        self.visible = Some(Arc::new(move |model| {
            previous.as_ref().is_none_or(|previous| previous(model)) && model.downcast_ref::<M>().is_some_and(&visible)
        }));
        self
    }

    /// The opposite of [`visible`](Self::visible): hides the action on records for which `hidden` holds.
    #[must_use]
    pub fn hidden<M: Model, F: Fn(&M) -> bool + Send + Sync + 'static>(self, hidden: F) -> Self {
        self.visible(move |model: &M| !hidden(model))
    }

    /// Prefills the dialog's form of a row action with the object `fill` returns for the record, such as
    /// `|post: &Post| json!({ "notify": post.author_id.is_some() })`.
    ///
    /// Without it, a form field takes the record's attribute of the same name, and without that the
    /// field's [`default`](crate::Field::default). Keys that are not form fields are ignored. Values
    /// travel with each row, so keep the closure cheap. Bulk and header actions only use field defaults.
    #[must_use]
    pub fn fill<M: Model, F: Fn(&M) -> Value + Send + Sync + 'static>(mut self, fill: F) -> Self {
        self.bind::<M>();
        self.fill = Some(Arc::new(move |model| {
            model.downcast_ref::<M>().map_or(Value::Null, &fill)
        }));
        self
    }

    /// Allows the action only on records for which `check` resolves to true, and refuses to run it on others.
    ///
    /// The check gets the request, for the user and the framework's policies. An unauthorized row action
    /// is left out of the row, and a row's `bulkActions` leaves out the bulk actions that are unauthorized
    /// for it. A bulk action skips the selected records that fail the check and reports how many in its
    /// notification; it answers 403 only when none passes. Checks added more than once must all pass.
    ///
    /// The check runs for each listed row (a few at a time) and for each selected record, so keep it to
    /// the policy's own work.
    #[must_use]
    pub fn authorize<M, F>(mut self, check: F) -> Self
    where
        M: Model,
        F: for<'a> Fn(&'a Request, &'a M) -> BoxFuture<'a, laravel::Result<bool>> + Send + Sync + 'static,
    {
        self.bind::<M>();
        self.checks
            .push(Arc::new(move |request, model| match model.downcast_ref::<M>() {
                Some(model) => check(request, model),
                None => Box::pin(async { Ok(false) }),
            }));
        self
    }

    /// Allows the action only when `check` resolves to true, for every placement: the whole action
    /// disappears from the table and answers 403 when run. Use it for header actions, which have no record.
    #[must_use]
    pub fn authorize_request<F>(mut self, check: F) -> Self
    where
        F: for<'a> Fn(&'a Request) -> BoxFuture<'a, laravel::Result<bool>> + Send + Sync + 'static,
    {
        self.gates.push(Arc::new(check));
        self
    }

    /// Runs `handler` for each targeted record, in order, with the validated form data (empty without a form).
    #[must_use]
    pub fn handle<M, F, Fut>(self, handler: F) -> Self
    where
        M: Model,
        F: Fn(M, Map<String, Value>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.handle_with(move |model, data, _| handler(model, data))
    }

    /// Like [`handle`](Self::handle), with an [`ActionContext`] for the current user, the request and the tenant.
    #[must_use]
    pub fn handle_with<M, F, Fut>(mut self, handler: F) -> Self
    where
        M: Model,
        F: Fn(M, Map<String, Value>, ActionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.bind::<M>();
        let handler = Arc::new(handler);
        self.behavior = Behavior::Records(Arc::new(move |records, data, cx| {
            let handler = handler.clone();
            let records = unbox::<M>(records);
            Box::pin(async move {
                for model in records {
                    handler(model, data.clone(), cx.clone()).await?;
                }
                Ok(())
            })
        }));
        self
    }

    /// Runs `handler` once with all targeted records, for work that is better done in one go.
    #[must_use]
    pub fn handle_all<M, F, Fut>(self, handler: F) -> Self
    where
        M: Model,
        F: Fn(Vec<M>, Map<String, Value>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.handle_all_with(move |models, data, _| handler(models, data))
    }

    /// Like [`handle_all`](Self::handle_all), with an [`ActionContext`].
    #[must_use]
    pub fn handle_all_with<M, F, Fut>(mut self, handler: F) -> Self
    where
        M: Model,
        F: Fn(Vec<M>, Map<String, Value>, ActionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.bind::<M>();
        self.behavior = Behavior::Records(Arc::new(move |records, data, cx| {
            Box::pin(handler(unbox::<M>(records), data, cx))
        }));
        self
    }

    /// Runs `handler` for a header action, which has no record.
    #[must_use]
    pub fn handle_header<F, Fut>(self, handler: F) -> Self
    where
        F: Fn(Map<String, Value>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.handle_header_with(move |data, _| handler(data))
    }

    /// Like [`handle_header`](Self::handle_header), with an [`ActionContext`].
    #[must_use]
    pub fn handle_header_with<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(Map<String, Value>, ActionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.behavior = Behavior::Header(Arc::new(move |data, cx| Box::pin(handler(data, cx))));
        self
    }

    pub(crate) async fn run_header(&self, request: &Arc<Request>) -> laravel::Result<Redirect> {
        let Behavior::Header(handler) = &self.behavior else {
            return Err(laravel::abort(404));
        };
        let data = match &self.form {
            Some(form) => {
                let input: Map<String, Value> = request.parse()?;
                let data = match input.get("data") {
                    Some(Value::Object(data)) => data.clone(),
                    _ => Map::new(),
                };
                form.validate_state(&FormState::new(Arc::clone(request), data))
                    .await?
                    .values
            }
            None => Map::new(),
        };
        handler(data, ActionContext::new(Arc::clone(request))).await?;
        if !notification::flashed() {
            self.notification(0, &RecordLabels::default()).send()?;
        }
        Ok(Redirect::back())
    }

    fn bind<M: Model>(&mut self) {
        let model = TypeId::of::<M>();
        assert!(
            self.model.is_none_or(|bound| bound == model),
            "the action `{}` is given closures for two different models",
            self.name
        );
        self.model = Some(model);
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn info(&self) -> ActionInfo<'_> {
        ActionInfo {
            name: &self.name,
            label: &self.label,
            description: self.description.as_deref(),
            confirmation: self.confirm,
            destructive: self.destructive,
            form: self.form.as_ref(),
            link: self.is_link(),
            builtin: self.builtin,
        }
    }

    pub(crate) fn exporting(config: export::Config) -> Self {
        let name = if config.bulk { "export_bulk" } else { "export" };
        let mut action = Self::make(name).label(config.label.clone()).icon("download");
        action.builtin = Some(if config.bulk {
            Builtin::ExportBulk
        } else {
            Builtin::Export
        });
        action.behavior = Behavior::Export(Arc::new(config));
        action
    }

    pub(crate) fn importing(import: import::Import) -> Self {
        let mut action = Self::make("import").label(import.label().to_owned()).icon("plus");
        action.builtin = Some(Builtin::Import);
        action.behavior = Behavior::Import(Arc::new(import));
        action
    }

    pub(crate) fn imported(&self) -> Option<&Arc<import::Import>> {
        match &self.behavior {
            Behavior::Import(import) => Some(import),
            _ => None,
        }
    }

    pub(crate) fn with_import(mut self, import: import::Import, form: Form) -> Self {
        self.behavior = Behavior::Import(Arc::new(import));
        self.form = Some(form);
        self
    }

    pub(crate) fn for_resource(mut self, slug: &str) -> Self {
        if let Behavior::Export(config) = &mut self.behavior {
            Arc::make_mut(config).resource = Some(slug.to_owned());
        }
        self
    }

    pub(crate) fn form_for(&self, columns: &[Column]) -> Option<Form> {
        match &self.behavior {
            Behavior::Export(config) => Some(config.form(columns)),
            _ => self.form.clone(),
        }
    }

    pub(crate) fn bound_to<M: Model>(&self) -> bool {
        self.model.is_none_or(|bound| bound == TypeId::of::<M>())
    }

    pub(crate) fn is_visible_for<M: Model>(&self, model: &M) -> bool {
        self.visible.as_ref().is_none_or(|visible| visible(model))
    }

    pub(crate) fn before_delete(
        mut self,
        hook: impl Fn(Map<String, Value>) -> BoxFuture<'static, laravel::Result<()>> + Send + Sync + 'static,
    ) -> Self {
        self.before_delete = Some(Arc::new(hook));
        self
    }

    pub(crate) fn builtin(&self) -> Option<Builtin> {
        self.builtin
    }

    /// Whether the request may use the action at all.
    pub(crate) async fn permitted(&self, request: &Request) -> laravel::Result<bool> {
        for gate in &self.gates {
            if !gate(request).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether the request may use the action on this record.
    pub(crate) async fn permitted_for<M: Model>(&self, request: &Request, model: &M) -> laravel::Result<bool> {
        for check in &self.checks {
            if !check(request, model).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The form values a row opens with: record attributes and `fill` results for the form's fields.
    pub(crate) fn dialog_values<M: Model>(&self, record: &Map<String, Value>, model: &M) -> Option<Map<String, Value>> {
        let form = self.form.as_ref()?;
        let mut values = Map::new();
        for field in &form.fields {
            if let Some(value) = record.get(&field.name).filter(|value| !value.is_null()) {
                values.insert(field.name.clone(), value.clone());
            }
        }
        if let Some(Value::Object(filled)) = self.fill.as_ref().map(|fill| fill(model)) {
            for field in &form.fields {
                if let Some(value) = filled.get(&field.name) {
                    values.insert(field.name.clone(), value.clone());
                }
            }
        }
        Some(values)
    }

    /// The URL of a row link: its own, or `table_url` for an edit action; none for other actions.
    pub(crate) fn link_for(&self, key: &str, table_url: Option<&dyn Fn(&str) -> String>) -> Option<String> {
        match &self.link {
            Link::Record(Some(url)) => Some(url(key)),
            Link::Record(None) => table_url.map(|url| url(key)),
            Link::Fixed(url) => Some(url.clone()),
            Link::None => None,
        }
    }

    /// The form of the action, for the options its relationship fields search.
    pub(crate) fn form_ref(&self) -> Option<&Form> {
        self.form.as_ref()
    }

    pub(crate) fn is_link(&self) -> bool {
        !matches!(self.link, Link::None)
    }

    fn is_delete(&self) -> bool {
        matches!(self.behavior, Behavior::Delete)
    }

    /// The action as the frontend receives it, with a form's relationship options loaded.
    ///
    /// With an `actions_url`, the form's relationship selects search the server at `{actions_url}/{name}/options/{field}`
    /// as the user types, instead of loading every option.
    pub(crate) async fn describe(
        &self,
        placement: Placement,
        labels: &RecordLabels,
        actions_url: Option<&str>,
        columns: &[Column],
        soft: bool,
    ) -> laravel::Result<ActionData> {
        let form = match self.form_for(columns) {
            Some(form) => {
                let form = match actions_url {
                    Some(url) => form
                        .options_url(format!("{url}/{}/options", self.name))
                        .state_url(format!("{url}/{}/form-state", self.name)),
                    None => form,
                };
                Some(form.resolve().await?)
            }
            None => None,
        };
        let delete = self.is_delete();
        let permanent = matches!(self.behavior, Behavior::ForceDelete);
        let restore = matches!(self.behavior, Behavior::Restore);
        let heading = self
            .heading
            .clone()
            .unwrap_or_else(|| match (delete, permanent, restore, placement) {
                (true, _, _, Placement::Bulk) => {
                    crate::i18n::lang::trans_with("action.delete_selected_confirm", [("label", labels.plural.as_str())])
                }
                (true, _, _, _) => {
                    crate::i18n::lang::trans_with("action.delete_confirm", [("label", labels.singular.as_str())])
                }
                (_, true, _, Placement::Bulk) => crate::i18n::lang::trans_with(
                    "action.force_delete_selected_confirm",
                    [("label", labels.plural.as_str())],
                ),
                (_, true, _, _) => {
                    crate::i18n::lang::trans_with("action.force_delete_confirm", [("label", labels.singular.as_str())])
                }
                (_, _, true, Placement::Bulk) => crate::i18n::lang::trans_with(
                    "action.restore_selected_confirm",
                    [("label", labels.plural.as_str())],
                ),
                (_, _, true, _) => {
                    crate::i18n::lang::trans_with("action.restore_confirm", [("label", labels.singular.as_str())])
                }
                _ => self.label.clone(),
            });
        let description = self
            .description
            .clone()
            .or_else(|| (delete && soft).then(|| crate::i18n::lang::trans("action.restore_later")))
            .or_else(|| (delete || permanent).then(|| crate::i18n::lang::trans("delete.description")));
        Ok(ActionData {
            name: self.name.clone(),
            label: self.label.clone(),
            icon: self.icon.clone(),
            icon_only: self.icon_only && self.icon.is_some(),
            color: self.color.clone(),
            confirmation: (self.confirm || (self.form.is_some() && self.confirm_label.is_some())).then(|| {
                Confirmation {
                    heading,
                    description,
                    confirm_label: self.confirm_label.clone().unwrap_or_else(|| self.label.clone()),
                }
            }),
            form,
            link: self.is_link(),
            url: match &self.link {
                Link::Fixed(url) if placement == Placement::Header => Some(url.clone()),
                _ => None,
            },
        })
    }

    /// What the action tells the user when its handler sent no notification of its own.
    fn outcome(done: &str, count: usize, labels: &RecordLabels) -> String {
        if count == 1 {
            crate::i18n::lang::trans_with(&format!("action.{done}_one"), [("label", capitalize(&labels.singular))])
        } else {
            crate::i18n::lang::trans_with(
                &format!("action.{done}_many"),
                [("count", count.to_string()), ("label", labels.plural.clone())],
            )
        }
    }

    fn notification(&self, count: usize, labels: &RecordLabels) -> Notification {
        if let Some(notification) = &self.success_notification {
            return notification.clone();
        }
        let title = if let Some(message) = &self.success_message {
            message.clone()
        } else if self.is_delete() {
            Self::outcome("deleted", count, labels)
        } else if matches!(self.behavior, Behavior::Restore) {
            Self::outcome("restored", count, labels)
        } else if matches!(self.behavior, Behavior::ForceDelete) {
            Self::outcome("force_deleted", count, labels)
        } else {
            crate::i18n::lang::trans_with("action.completed", [("label", self.label.as_str())])
        };
        Notification::make().title(title).success()
    }
}

fn unbox<M: Model>(records: Records) -> Vec<M> {
    *records
        .downcast::<Vec<M>>()
        .expect("an action's records are loaded as the model its closures take")
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

pub(crate) struct ActionInfo<'a> {
    pub name: &'a str,
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub confirmation: bool,
    pub destructive: bool,
    pub form: Option<&'a Form>,
    pub link: bool,
    pub builtin: Option<Builtin>,
}

/// What a table calls its records, for default dialogs and toasts.
#[derive(Debug, Clone)]
pub(crate) struct RecordLabels {
    pub singular: String,
    pub plural: String,
}

impl Default for RecordLabels {
    fn default() -> Self {
        Self {
            singular: "record".into(),
            plural: "records".into(),
        }
    }
}

/// An action as serialized in `TableData`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionData {
    pub name: String,
    pub label: String,
    pub icon: Option<String>,
    /// True when tables show only the icon, with the label as tooltip.
    pub icon_only: bool,
    pub color: String,
    pub confirmation: Option<Confirmation>,
    pub form: Option<Form>,
    /// True for links: row links carry their URL in `row.actions`, header links in `url`.
    pub link: bool,
    pub url: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Confirmation {
    pub heading: String,
    pub description: Option<String>,
    pub confirm_label: String,
}

/// An action on a row as serialized in `Row`: which action is available, and where a link goes.
#[derive(Debug, Serialize)]
pub struct RowAction {
    pub name: String,
    pub url: Option<String>,
    /// The values the action's form opens with for this row; only actions with a form have them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Map<String, Value>>,
}

/// A row link to the record's view page. Resources with [`has_view`](crate::Resource::has_view) add it by default.
pub struct ViewAction;

impl ViewAction {
    pub fn make() -> Action {
        let mut action = Action::make("view").label("View").icon("eye").icon_button();
        action.link = Link::Record(None);
        action.builtin = Some(Builtin::View);
        action
    }
}

/// A row link to the record's edit page (the table's [`record_url`](Table::record_url)).
pub struct EditAction;

impl EditAction {
    pub fn make() -> Action {
        let mut action = Action::make("edit").label("Edit").icon("pencil").icon_button();
        action.link = Link::Record(None);
        action.builtin = Some(Builtin::Edit);
        action
    }
}

/// Deletes the row after a confirmation.
pub struct DeleteAction;

impl DeleteAction {
    pub fn make() -> Action {
        let mut action = Action::make("delete")
            .label("Delete")
            .icon("trash")
            .icon_button()
            .color("red")
            .destructive();
        action.behavior = Behavior::Delete;
        action.builtin = Some(Builtin::Delete);
        action
    }
}

/// Deletes the selected rows after a confirmation.
pub struct DeleteBulkAction;

impl DeleteBulkAction {
    pub fn make() -> Action {
        let mut action = Action::make("delete_bulk")
            .label("Delete selected")
            .icon("trash")
            .color("red")
            .destructive();
        action.behavior = Behavior::Delete;
        action.builtin = Some(Builtin::DeleteBulk);
        action
    }
}
