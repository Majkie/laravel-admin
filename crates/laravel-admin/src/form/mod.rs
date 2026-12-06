//! Form schemas: [`Form`], [`Field`], and the field builders.
//!
//! A form works on its own in any handler: [`Form::validate`] checks a request against the
//! fields' rules and [`Form::resolve`] loads relationship options before the form is rendered.
//!
//! # Reactive forms
//!
//! Forms react to their own values in two ways that share one definition:
//!
//! - **Declarative conditions** ([`visible_when`](Field::visible_when), [`disabled_when`](Field::disabled_when),
//!   [`required_when`](Field::required_when)) are small expressions over other fields' values, see
//!   [`Condition`](crate::Condition). The browser evaluates them instantly, with no round trip, and the server
//!   enforces the same expression when validating: a hidden or disabled field is not validated, and its
//!   submitted value is ignored, so the record keeps what it had.
//! - **Server-driven closures** run Rust when a field marked [`live`](Field::live) changes: dependent
//!   [`options_using`](Select::options_using) and [`depends_on`](Select::depends_on) selects,
//!   [`after_state_updated`](Field::after_state_updated) to set other fields,
//!   [`visible_using`](Field::visible_using) and [`disabled_using`](Field::disabled_using) for what conditions
//!   cannot express, and live validation such as [`unique`](Field::unique) on blur.
//!
//! Closures receive a [`FormState`] and are async, with no `Box::pin`. The browser asks a JSON endpoint,
//! [`Form::state_url`], rather than making an Inertia visit: a visit adds history entries, cancels other
//! visits, and re-renders the page's props. The endpoint takes `{ state, previous, changed, validate }` and
//! answers only what the closures produced, see [`LiveResponse`]; the browser aborts a stale request when a
//! newer one starts and never overwrites a field the user edited after asking.
//!
//! ```ignore
//! Form::make()
//!     .field(TextInput::make("title").required().after_state_updated(|state| async move {
//!         if state.string("slug") == slugify(&state.old::<String>("title").unwrap_or_default()) {
//!             state.set("slug", slugify(&state.string("title")));
//!         }
//!         Ok(())
//!     }))
//!     .field(TextInput::make("slug").unique(Post::slug))
//!     .field(Select::make("status").options([("draft", "Draft"), ("rejected", "Rejected")]))
//!     .field(
//!         Textarea::make("reason")
//!             .visible_when(field("status").eq("rejected"))
//!             .required_when(field("status").eq("rejected")),
//!     )
//! ```

use std::any::TypeId;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use laravel::http::{Json, Request};
use laravel::model::Model;
use laravel::task;
use laravel::validation::{InvalidInput, Rule, Rules, ValidationError};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::form::choice::{
    BoxFuture, OPTION_LIMIT, OptionsPage, ids_param, pick, record, search_term, state_param, text,
};
use crate::resource::BoxFuture as Boxed;

pub(crate) mod choice;
pub(crate) mod condition;
mod create_option;
mod editors;
mod field;
mod fields;
mod inputs;
mod layout;
mod live;
pub(crate) mod state;
mod uploads;

pub use editors::{EditorTool, MarkdownEditor, RichEditor, sanitize_html};
pub(crate) use field::field_builder;
pub use field::{Field, FieldNames, Live, LiveTrigger};
use field::{blank, selected};
pub use fields::{
    CheckboxList, ColorPicker, DatePicker, DateTimePicker, Hidden, KeyValue, NumberInput, Placeholder, Radio, Repeater,
    TagsInput, TimePicker, Toggle, ToggleButtons,
};
pub use inputs::{Checkbox, MultiSelect, Select, TextInput, Textarea};
pub use layout::{Fieldset, Grid, Section, Span, Step, Tab, Tabs, Wizard};
use layout::{Node, adopt, prune};
use live::drop_unoffered;
pub use live::{FieldPatch, LiveRequest, LiveResponse, Validated};
pub use state::FormState;
pub use uploads::{FileUpload, ImageUpload, Visibility};

type Hook<T> = Arc<dyn Fn(FormState) -> BoxFuture<T> + Send + Sync>;
type KeyRule = Arc<dyn Fn(Option<&Value>) -> Rule + Send + Sync>;

/// The values of a form that has none yet, for the fields of a repeater's items.
static NO_VALUES: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);

/// How many fields load their options or keys at once.
const CONCURRENCY: usize = 4;

/// What a form holds: a [`Field`] or a layout that arranges fields. Every field builder converts into one.
#[derive(Debug, Clone)]
pub enum Component {
    Field(Box<Field>),
    Section(Section),
    Grid(Grid),
    Fieldset(Fieldset),
    Tabs(Tabs),
    Wizard(Wizard),
}

impl From<Field> for Component {
    fn from(field: Field) -> Self {
        Self::Field(Box::new(field))
    }
}

/// A form schema, serialized as `{ fields: [..], layout: [..], columns }`.
///
/// `fields` holds every field once, in order, whatever the layout nests them in: validation, defaults,
/// and live patches work by field name. `layout` is the tree the browser renders, see [`Section`].
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Form {
    pub fields: Vec<Field>,
    layout: Vec<Node>,
    /// How many columns the form's grid has on a wide screen; one on a phone.
    #[serde(skip_serializing_if = "Option::is_none")]
    columns: Option<u32>,
    /// Where live fields ask for server-driven updates; see [`state_url`](Self::state_url).
    #[serde(skip_serializing_if = "Option::is_none")]
    state_url: Option<String>,
    #[serde(skip)]
    options_url: Option<String>,
    #[serde(skip)]
    create_option_url: Option<String>,
}

impl Form {
    #[must_use]
    pub fn make() -> Self {
        Self::default()
    }

    /// Sets the components, replacing any added before. A component is a field or a layout such as a
    /// [`Section`]; use [`field`](Self::field) to mix builders of different types.
    #[must_use]
    pub fn schema<C: Into<Component>>(mut self, components: impl IntoIterator<Item = C>) -> Self {
        self.fields.clear();
        self.layout.clear();
        for component in components {
            self.add(component.into());
        }
        self
    }

    /// Appends one field or layout component.
    #[must_use]
    pub fn field(mut self, component: impl Into<Component>) -> Self {
        self.add(component.into());
        self
    }

    /// Appends one component; the same as [`field`](Self::field), for layouts.
    #[must_use]
    pub fn component(self, component: impl Into<Component>) -> Self {
        self.field(component)
    }

    /// The number of columns of the form's grid on a wide screen (one on a phone). Fields span one column
    /// unless they call [`column_span`](Field::column_span) or [`column_span_full`](Field::column_span_full).
    #[must_use]
    pub fn columns(mut self, columns: u32) -> Self {
        self.columns = Some(columns.clamp(1, 6));
        self
    }

    /// Removes the field `name` from the form and its layout.
    pub(crate) fn without(mut self, name: &str) -> Self {
        self.fields.retain(|field| field.name != name);
        prune(&mut self.layout, name);
        self
    }

    fn add(&mut self, component: Component) {
        let node = adopt(&mut self.fields, component, None);
        self.layout.push(node);
        self.wire();
    }

    /// Makes every field that another field depends on [`live`](Field::live), so the dependent field's
    /// options, visibility, or scope refresh when it changes.
    fn wire(&mut self) {
        let watched: HashSet<String> = self
            .fields
            .iter()
            .flat_map(|field| field.reactive.reacts_to.iter().cloned())
            .collect();
        for field in &mut self.fields {
            if field.live.is_none() && watched.contains(&field.name) {
                field.live = Some(Live::implicit());
            }
        }
    }

    /// The URL live fields post `{ state, previous, changed, validate }` to as the user edits them.
    ///
    /// Route it to a handler that calls [`state_update`](Self::state_update). Without it, the form still
    /// enforces its conditions and rules on submit, but live fields do not reach the server as the user types.
    #[must_use]
    pub fn state_url(mut self, url: impl Into<String>) -> Self {
        self.state_url = Some(url.into());
        self
    }

    /// The URL searchable relationship fields fetch their options from, as `{url}/{field}`.
    ///
    /// Route it to a handler that calls [`options`](Self::options). Without it, relationship fields
    /// load every option up front, as if they were preloaded.
    #[must_use]
    pub fn options_url(mut self, url: impl Into<String>) -> Self {
        self.options_url = Some(url.into());
        self
    }

    #[must_use]
    pub fn create_option_url(mut self, url: impl Into<String>) -> Self {
        self.create_option_url = Some(url.into());
        self
    }

    /// Loads the options of relationship fields into their props.
    ///
    /// Use [`resolve_with`](Self::resolve_with) to also label the selected values of searchable fields, and
    /// [`resolve_in`](Self::resolve_in) to run the form's server-driven closures too.
    pub async fn resolve(self) -> laravel::Result<Self> {
        self.resolve_with(&Map::new()).await
    }

    /// Like [`resolve`](Self::resolve), where `values` are the form's current values.
    ///
    /// A searchable relationship field loads only the rows its value selects, with one query, and the
    /// control fetches the rest as the user types. A preloaded field loads every row.
    pub async fn resolve_with(self, values: &Map<String, Value>) -> laravel::Result<Self> {
        self.resolve_inner(values, None).await
    }

    /// Like [`resolve_with`](Self::resolve_with) for the values of `state`, and also runs the closures of
    /// [`options_using`](Select::options_using), [`visible_using`](Field::visible_using),
    /// [`disabled_using`](Field::disabled_using), and [`depends_on`](Select::depends_on), so the first
    /// render already shows the right options and fields.
    pub async fn resolve_in(self, state: &FormState) -> laravel::Result<Self> {
        let mut form = self.resolve_inner(&state.values(), Some(state)).await?;
        for (name, patch) in form.dynamic(state, None, false).await? {
            if let Some(field) = form.fields.iter_mut().find(|field| field.name == name) {
                patch.apply(field);
            }
        }
        Ok(form)
    }

    /// Boxed, since a repeater's fields resolve with the same function.
    fn resolve_inner<'a>(
        self,
        values: &'a Map<String, Value>,
        state: Option<&'a FormState>,
    ) -> Boxed<'a, laravel::Result<Self>> {
        Box::pin(self.resolve_fields(values, state))
    }

    async fn resolve_fields(mut self, values: &Map<String, Value>, state: Option<&FormState>) -> laravel::Result<Self> {
        let options_url = self.options_url.as_deref();
        let sources: Vec<_> = self
            .fields
            .iter()
            .enumerate()
            .filter_map(|(index, field)| Some((index, field, field.source.as_ref()?)))
            .collect();
        let loaded = task::map(sources, CONCURRENCY, |(index, field, source)| async move {
            let searchable = options_url.is_some() && !source.preload;
            let choices = if searchable {
                source.loader.find(&selected(values.get(&field.name))).await?
            } else {
                source.loader.all_in(state).await?
            };
            Ok::<_, laravel::Error>((index, searchable, choices))
        })
        .await?;
        for (index, searchable, choices) in loaded {
            let field = &mut self.fields[index];
            if let (true, Some(url)) = (searchable, &self.options_url) {
                field.props.insert("searchable".into(), true.into());
                field
                    .props
                    .insert("optionsUrl".into(), format!("{url}/{}", field.name).into());
                if !field.reactive.reacts_to.is_empty() && field.reactive.scope.is_some() {
                    field
                        .props
                        .insert("dependsOn".into(), field.reactive.reacts_to.clone().into());
                }
            }
            field.props.insert("options".into(), serde_json::to_value(choices)?);
        }
        self.preview_uploads(values).await;
        for field in &mut self.fields {
            if let Some(nested) = field.nested.take() {
                field.nested = Some(Box::new((*nested).resolve_inner(&NO_VALUES, state).await?));
            }
        }
        self.publish_create_options(state).await?;
        Ok(self)
    }

    /// Answers the options request of the relationship field `name`, as JSON `{ options, hasMore }`.
    ///
    /// - `?search=..` returns the first 25 rows whose label contains the term. A field with a
    ///   [`depends_on`](Select::depends_on) scope applies it with the form values in `?state={json}`, which
    ///   the browser fills with the fields the scope depends on.
    /// - `?ids=1&ids=2` returns just those rows, whatever the scope, so a select can label a value it was
    ///   given, such as the prefilled value of an action's dialog, with one query.
    ///
    /// Route [`options_url`](Self::options_url) to a handler that calls this with the field name.
    /// A name that is not a relationship field is a 404.
    pub async fn options(&self, name: &str, request: &Arc<Request>) -> laravel::Result<Json<OptionsPage>> {
        let field = self
            .fields
            .iter()
            .find(|field| field.name == name)
            .ok_or_else(|| laravel::abort(404))?;
        let source = field.source.as_ref().ok_or_else(|| laravel::abort(404))?;
        if let Some(ids) = ids_param(request) {
            let options = source.loader.find(&ids).await?;
            return Ok(Json(OptionsPage {
                options,
                has_more: false,
            }));
        }
        let state = field
            .reactive
            .scope
            .is_some()
            .then(|| FormState::new(Arc::clone(request), state_param(request)));
        Ok(Json(
            source
                .loader
                .search_in(&search_term(request), OPTION_LIMIT, state.as_ref())
                .await?,
        ))
    }

    /// Answers a live request of the browser: runs the closures of the fields that changed and returns what
    /// they produced, as JSON `LiveResponse`.
    ///
    /// Route [`state_url`](Self::state_url) to a handler that calls this. To give closures the record being
    /// edited, build the state yourself and call [`react`](Self::react).
    pub async fn state_update(&self, request: Arc<Request>) -> laravel::Result<Json<LiveResponse>> {
        let live = LiveRequest::from_request(&request)?;
        let state = live.state(request);
        Ok(Json(self.react(&state, &live.validate).await?))
    }

    /// Runs the live closures for `state` and validates the fields in `validate`.
    ///
    /// In order: the [`after_state_updated`](Field::after_state_updated) closures of the fields in
    /// [`state.changed()`](FormState::changed); the options, visibility, and scope of the fields that
    /// react to what changed (and, in turn, to what those closures set or cleared); then the rules of the
    /// `validate` fields. Only the fields that need to change come back.
    pub async fn react(&self, state: &FormState, validate: &[String]) -> laravel::Result<LiveResponse> {
        for name in state.changed() {
            if let Some(field) = self.fields.iter().find(|field| field.name == *name) {
                for hook in &field.reactive.after_updated {
                    hook(state.clone()).await?;
                }
            }
        }
        let mut fields = BTreeMap::new();
        let mut triggers: HashSet<String> = state.changed().iter().cloned().chain(state.patched()).collect();
        for _ in 0..=self.fields.len() {
            let before: HashSet<String> = state.patched().into_iter().collect();
            fields.extend(self.dynamic(state, Some(&triggers), true).await?);
            triggers = state
                .patched()
                .into_iter()
                .filter(|name| !before.contains(name))
                .collect();
            if triggers.is_empty() {
                break;
            }
        }
        let (errors, validated) = self.validate_fields(state, validate).await?;
        Ok(LiveResponse {
            state: state.patches(),
            fields,
            errors,
            validated,
        })
    }

    /// Evaluates the server-driven closures of the fields that react to `triggers` (every field when
    /// none), and with `clear` empties a select whose value its new options no longer include.
    async fn dynamic(
        &self,
        state: &FormState,
        triggers: Option<&HashSet<String>>,
        clear: bool,
    ) -> laravel::Result<BTreeMap<String, FieldPatch>> {
        let mut patches = BTreeMap::new();
        for field in &self.fields {
            let reactive = &field.reactive;
            let scoped = field.source.is_some() && reactive.scope.is_some();
            if reactive.options.is_none()
                && reactive.visible.is_none()
                && reactive.disabled.is_none()
                && reactive.content.is_none()
                && !scoped
            {
                continue;
            }
            let reacts = reactive.reacts_to.is_empty()
                || triggers.is_none_or(|triggers| reactive.reacts_to.iter().any(|name| triggers.contains(name)));
            if !reacts {
                continue;
            }
            let mut patch = FieldPatch::default();
            if let Some(visible) = &reactive.visible {
                patch.hidden = Some(!visible(state.clone()).await?);
            }
            if let Some(disabled) = &reactive.disabled {
                patch.disabled = Some(disabled(state.clone()).await?);
            }
            if let Some(content) = &reactive.content {
                patch.content = Some(content(state.clone()).await?);
            }
            let choices = if let Some(options) = &reactive.options {
                Some(options(state.clone()).await?)
            } else if let (true, Some(source)) = (scoped, &field.source) {
                let selected = selected(state.value(&field.name).as_ref());
                Some(if source.preload || self.options_url.is_none() {
                    source.loader.all_in(Some(state)).await?
                } else {
                    source.loader.find_in(&selected, Some(state)).await?
                })
            } else {
                None
            };
            if let Some(choices) = choices {
                if clear {
                    drop_unoffered(state, field, &choices);
                }
                patch.options = Some(choices);
            }
            patches.insert(field.name.clone(), patch);
        }
        Ok(patches)
    }

    /// The form's own field named `name`.
    fn named(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }

    /// Validates the rules of the `names` fields against the state, for the errors of a live request.
    ///
    /// Returns the first message of each failing field, and the names that were checked.
    async fn validate_fields(
        &self,
        state: &FormState,
        names: &[String],
    ) -> laravel::Result<(BTreeMap<String, String>, Vec<String>)> {
        let only: HashSet<&str> = names
            .iter()
            .filter(|name| self.named(name).is_some())
            .map(String::as_str)
            .collect();
        if only.is_empty() {
            return Ok((BTreeMap::new(), Vec::new()));
        }
        let input = state.values();
        let activity = self.activity(&input, Some(state)).await?;
        let checked = self.check(&input, Some(state), &activity, Some(&only)).await?;
        let errors = checked
            .errors
            .errors()
            .iter()
            .filter_map(|(name, messages)| Some((name.clone(), messages.first()?.clone())))
            .collect();
        let validated = self
            .fields
            .iter()
            .filter(|field| only.contains(field.name.as_str()))
            .map(|field| field.name.clone())
            .collect();
        Ok((errors, validated))
    }

    /// Validates the request body against the fields' rules and returns the submitted field values.
    ///
    /// Fields hidden or disabled by their [conditions](Field::visible_when) are neither validated nor
    /// returned. Closures such as [`visible_using`](Field::visible_using) need a [`FormState`], see
    /// [`validate_state`](Self::validate_state), and are skipped here.
    ///
    /// Failures become a redirect back with errors, or a 422 for JSON requests.
    pub async fn validate(&self, request: &Request) -> laravel::Result<Map<String, Value>> {
        self.validate_input(request.parse()?).await
    }

    /// Validates already-parsed `input`, such as the `data` object of an action request.
    ///
    /// A relationship field's keys must exist, which takes one query per field. Its value comes back
    /// as the keys in their own JSON type, such as numbers for an integer key. Server-driven closures
    /// are skipped, as in [`validate`](Self::validate).
    pub async fn validate_input(&self, input: Map<String, Value>) -> laravel::Result<Map<String, Value>> {
        let activity = self.activity(&input, None).await?;
        let checked = self.check(&input, None, &activity, None).await?.commit().await?;
        checked.into_result().map(|validated| validated.values)
    }

    /// Validates the values of `state`, running the closures that need it: the options a
    /// [`options_using`](Select::options_using) select may hold, the scope of a
    /// [`depends_on`](Select::depends_on) select, [`visible_using`](Field::visible_using) and
    /// [`disabled_using`](Field::disabled_using), and the record a [`unique`](Field::unique) rule skips.
    pub async fn validate_state(&self, state: &FormState) -> laravel::Result<Validated> {
        let input = state.values();
        let activity = self.activity(&input, Some(state)).await?;
        self.check(&input, Some(state), &activity, None)
            .await?
            .commit()
            .await?
            .into_result()
    }

    /// Which fields take part, given the values: hidden or disabled by a condition or a closure,
    /// and required by `required` or a [`required_when`](Field::required_when) condition.
    async fn activity(&self, values: &Map<String, Value>, state: Option<&FormState>) -> laravel::Result<Vec<Activity>> {
        let mut activity = Vec::with_capacity(self.fields.len());
        for field in &self.fields {
            let mut active = !field.display()
                && field.visible_when.as_ref().is_none_or(|visible| visible.eval(values))
                && !field
                    .disabled_when
                    .as_ref()
                    .is_some_and(|disabled| disabled.eval(values));
            if let (true, Some(state)) = (active, state) {
                if let Some(visible) = &field.reactive.visible {
                    active = visible(state.clone()).await?;
                }
                if let (true, Some(disabled)) = (active, &field.reactive.disabled) {
                    active = !disabled(state.clone()).await?;
                }
            }
            let required = field.required || field.required_when.as_ref().is_some_and(|when| when.eval(values));
            activity.push(Activity { active, required });
        }
        Ok(activity)
    }

    /// Runs the rules of the active fields, or of those in `only`, and checks their relationships.
    ///
    /// Boxed, since a repeater's items are checked with the same function.
    fn check<'a>(
        &'a self,
        input: &'a Map<String, Value>,
        state: Option<&'a FormState>,
        activity: &'a [Activity],
        only: Option<&'a HashSet<&'a str>>,
    ) -> Boxed<'a, laravel::Result<Checked>> {
        Box::pin(self.check_now(input, state, activity, only))
    }

    async fn check_now(
        &self,
        input: &Map<String, Value>,
        state: Option<&FormState>,
        activity: &[Activity],
        only: Option<&HashSet<&str>>,
    ) -> laravel::Result<Checked> {
        let included = |index: usize| {
            activity[index].active && only.is_none_or(|only| only.contains(self.fields[index].name.as_str()))
        };
        let rules = self.rules_for(state, activity, &included).await?;
        let mut errors = match rules.validate(input).await {
            Ok(()) => InvalidInput::new(),
            Err(ValidationError::Invalid(errors)) => errors,
            Err(failure) => return Err(failure.into()),
        };
        let names = self
            .fields
            .iter()
            .enumerate()
            .filter(|(index, _)| included(*index))
            .map(|(_, field)| field.name.as_str());
        let mut values = pick(input, names);
        let relationships: HashSet<&str> = self
            .fields
            .iter()
            .enumerate()
            .filter(|(index, _)| included(*index))
            .map(|(_, field)| field.name.as_str())
            .collect();
        self.check_relationships(&mut values, &mut errors, state, &relationships)
            .await?;
        let mut uploads = Vec::new();
        self.check_items(input, &mut values, &mut errors, &relationships, &mut uploads)
            .await?;
        self.check_uploads(&mut values, &mut errors, state, &relationships, &mut uploads)
            .await?;
        self.sanitize_editors(&mut values, &relationships);
        let ignored = self
            .fields
            .iter()
            .zip(activity)
            .filter(|(field, activity)| !activity.active && !field.display())
            .map(|(field, _)| field.name.clone())
            .collect();
        Ok(Checked {
            values,
            errors,
            ignored,
            uploads,
        })
    }

    /// Validates each item of the [`Repeater`] fields with the rules of the repeater's own fields, and
    /// reports a failure under the item's path, such as `items.2.name`. The values returned hold only what
    /// each item's own fields accepted.
    async fn check_items(
        &self,
        input: &Map<String, Value>,
        values: &mut Map<String, Value>,
        errors: &mut InvalidInput,
        included: &HashSet<&str>,
        uploads: &mut Vec<uploads::Pending>,
    ) -> laravel::Result<()> {
        for field in &self.fields {
            let Some(nested) = &field.nested else { continue };
            if !included.contains(field.name.as_str()) || errors.errors().contains_key(&field.name) {
                continue;
            }
            let Some(Value::Array(items)) = input.get(&field.name) else {
                continue;
            };
            let mut accepted = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let path = format!("{}.{index}", field.name);
                let Value::Object(item) = item else {
                    errors.add(
                        &path,
                        crate::i18n::lang::trans_with(
                            "validation.item_invalid",
                            [("label", crate::i18n::lang::label(&field.label))],
                        ),
                    );
                    continue;
                };
                let activity = nested.activity(item, None).await?;
                let checked = nested.check(item, None, &activity, None).await?;
                for (name, messages) in checked.errors.errors() {
                    for message in messages {
                        errors.add(format!("{path}.{name}"), message.clone());
                    }
                }
                uploads.extend(checked.uploads);
                accepted.push(Value::Object(checked.values));
            }
            values.insert(field.name.clone(), Value::Array(accepted));
        }
        Ok(())
    }

    /// Adds an error for each relationship field whose keys are not all rows of the related model.
    async fn check_relationships(
        &self,
        values: &mut Map<String, Value>,
        errors: &mut InvalidInput,
        state: Option<&FormState>,
        included: &HashSet<&str>,
    ) -> laravel::Result<()> {
        let mut checks = Vec::new();
        for field in &self.fields {
            let Some(source) = &field.source else { continue };
            if !included.contains(field.name.as_str()) || errors.errors().contains_key(&field.name) {
                continue;
            }
            let Some(value) = values.get(&field.name).filter(|value| !blank(value)) else {
                continue;
            };
            let many = field.pivot().is_some();
            let given = match value {
                Value::Array(keys) if many => keys.clone(),
                _ if many => {
                    errors.add(
                        &field.name,
                        crate::i18n::lang::trans_with(
                            "validation.selected_invalid",
                            [("label", crate::i18n::lang::label(&field.label))],
                        ),
                    );
                    continue;
                }
                value => vec![value.clone()],
            };
            checks.push((field, source, many, given));
        }
        let found = task::map(&checks, CONCURRENCY, |(_, source, _, given)| {
            source.loader.find_in(given, state)
        })
        .await?;
        for ((field, source, many, given), found) in checks.iter().zip(found) {
            let distinct = given
                .iter()
                .map(|key| source.loader.normalize(key).map(|key| key.to_string()))
                .collect::<Option<HashSet<_>>>()
                .map(|keys| keys.len());
            if distinct != Some(found.len()) {
                errors.add(
                    &field.name,
                    crate::i18n::lang::trans_with(
                        "validation.selected_invalid",
                        [("label", crate::i18n::lang::label(&field.label))],
                    ),
                );
                continue;
            }
            let mut keys = found.into_iter().map(|choice| choice.value);
            let value = if *many {
                Value::Array(keys.collect())
            } else {
                keys.next().unwrap_or(Value::Null)
            };
            values.insert(field.name.clone(), value);
        }
        Ok(())
    }

    pub(crate) fn tenant_tables(&self) -> Vec<String> {
        self.fields
            .iter()
            .filter_map(|field| field.source.as_ref()?.loader.tenant_table().map(str::to_owned))
            .collect()
    }

    /// Whether any field saves to a many-to-many relation, which [`sync_relations`](Self::sync_relations) writes.
    #[must_use]
    pub fn has_relations(&self) -> bool {
        self.fields.iter().any(|field| field.pivot().is_some())
    }

    /// The keys currently linked to `model` by each many-to-many field, for the values of its edit form.
    pub async fn relation_values<M: Model + Serialize>(&self, model: &M) -> laravel::Result<Map<String, Value>> {
        let parent = record(model).get(M::META.key.name()).cloned().unwrap_or(Value::Null);
        let pivots: Vec<_> = self
            .fields
            .iter()
            .filter_map(|field| Some((field, field.pivot()?)))
            .collect();
        let linked = task::map(pivots, CONCURRENCY, |(field, pivot)| {
            let parent = &parent;
            async move { Ok::<_, laravel::Error>((field.name.clone(), Value::Array(pivot.related_keys(parent).await?))) }
        })
        .await?;
        Ok(linked.into_iter().collect())
    }

    /// Replaces the rows linked to `model` with the validated keys of each many-to-many field.
    ///
    /// A field the request did not send is left alone; an empty list unlinks everything. Run it in the
    /// same transaction as the write of `model`.
    ///
    /// # Panics
    ///
    /// Panics when a many-to-many field belongs to a model other than `M`.
    pub async fn sync_relations<M: Model>(&self, model: &M, values: &Map<String, Value>) -> laravel::Result<()> {
        for field in &self.fields {
            let Some(pivot) = field.pivot() else { continue };
            assert!(
                pivot.parent_type() == TypeId::of::<M>(),
                "the field `{}` is a relationship of a different model than the one saved",
                field.name
            );
            if let Some(Value::Array(keys)) = values.get(&field.name) {
                pivot.sync(model, keys.clone()).await?;
            }
        }
        Ok(())
    }

    /// Picks the form's values out of a serialized record.
    ///
    /// A password never leaves the server, and a [`Placeholder`] has no value.
    #[must_use]
    pub fn values(&self, record: &Map<String, Value>) -> Map<String, Value> {
        pick(
            record,
            self.fields
                .iter()
                .filter(|field| !field.secret() && !field.display())
                .map(|field| field.name.as_str()),
        )
    }

    /// Initial values from the request's query string, such as `?author_id=3`, for the form's fields.
    ///
    /// A field with options takes the matching option's own value, a relationship field the key of the
    /// row it names, and other fields the text. A relationship field looks its key up with one query.
    pub async fn query_values(&self, request: &Request) -> laravel::Result<Map<String, Value>> {
        let query = request.uri().query().unwrap_or_default();
        let query: HashMap<_, _> = form_urlencoded::parse(query.as_bytes()).collect();
        let mut values = Map::new();
        for field in self.fields.iter().filter(|field| !field.secret() && !field.display()) {
            let Some(given) = query.get(field.name.as_str()).filter(|given| !given.is_empty()) else {
                continue;
            };
            let value = match (&field.source, field.props.get("options")) {
                (Some(source), _) => {
                    let found = source.loader.find(&[Value::String(given.to_string())]).await?;
                    found.into_iter().next().map(|choice| choice.value)
                }
                (None, Some(Value::Array(options))) => options
                    .iter()
                    .find(|option| text(&option["value"]) == **given)
                    .map(|option| option["value"].clone()),
                (None, _) => Some(Value::String(given.to_string())),
            };
            if let Some(value) = value {
                values.insert(field.name.clone(), value);
            }
        }
        Ok(values)
    }

    /// The rules of every field, with labels, plus `one_of` for fields with static options.
    ///
    /// Conditions and closures are not applied, so every field counts; relationship fields are checked
    /// by [`validate_input`](Self::validate_input) instead, against the database.
    #[must_use]
    pub fn rules(&self) -> Rules {
        self.fields
            .iter()
            .filter(|field| !field.display())
            .fold(Rules::new(), |rules, field| {
                let offered = match (&field.source, field.props.get("options")) {
                    (None, Some(Value::Array(options))) if field.reactive.options.is_none() => {
                        Some(options.iter().map(|option| text(&option["value"])).collect())
                    }
                    _ => None,
                };
                field.declare(rules, field.rules.clone(), offered, field.required)
            })
    }

    /// [`rules`](Self::rules) for the fields `included` selects, as the values and state decide them.
    async fn rules_for(
        &self,
        state: Option<&FormState>,
        activity: &[Activity],
        included: &impl Fn(usize) -> bool,
    ) -> laravel::Result<Rules> {
        let mut rules = Rules::new();
        for (index, field) in self.fields.iter().enumerate() {
            if !included(index) {
                continue;
            }
            let mut field_rules = field.rules.clone();
            let mut offered = None;
            if field.source.is_none() {
                offered = match (&field.reactive.options, state) {
                    (Some(options), Some(state)) => Some(
                        options(state.clone())
                            .await?
                            .into_iter()
                            .map(|choice| text(&choice.value))
                            .collect(),
                    ),
                    (Some(_), None) => None,
                    (None, _) => match field.props.get("options") {
                        Some(Value::Array(options)) => {
                            Some(options.iter().map(|option| text(&option["value"])).collect::<Vec<_>>())
                        }
                        _ => None,
                    },
                };
            }
            let record_key = state.and_then(FormState::record_key);
            field_rules.extend(field.reactive.key_rules.iter().map(|rule| rule(record_key)));
            let required = activity[index].required;
            if required && !field.required {
                field_rules.push(Rule::required());
            }
            rules = field.declare(rules, field_rules, offered, required);
        }
        Ok(rules)
    }

    /// Values for each field of a form that has not been edited: the given `values`, else the field's
    /// [`default`](Field::default). What a fresh create page holds.
    #[must_use]
    pub fn initial(&self, values: &Map<String, Value>) -> Map<String, Value> {
        let mut initial = values.clone();
        for field in &self.fields {
            if let (false, Some(default)) = (initial.contains_key(&field.name), &field.default) {
                initial.insert(field.name.clone(), default.clone());
            }
        }
        initial
    }

    /// What to submit in place of the values of the fields a [`Validated`] ignored: the record's stored
    /// value when editing, else the field's default, else nothing.
    ///
    /// A blank password is dropped, so the stored one stays, and the items of a repeater are replaced by the
    /// ones that were validated, without the fields an item's own conditions hid.
    pub(crate) fn overrides(&self, validated: &Validated, state: &FormState) -> Vec<(String, Option<Value>)> {
        let mut overrides: Vec<_> = validated
            .ignored
            .iter()
            .map(|name| {
                let field = self.named(name);
                let stored = state
                    .record_values()
                    .and_then(|record| record.get(name))
                    .filter(|_| !field.is_some_and(Field::secret))
                    .cloned();
                let fallback = field.and_then(|field| field.default.clone());
                (name.clone(), stored.or(fallback))
            })
            .collect();
        let submitted = state.values();
        for field in &self.fields {
            if field.secret()
                && !validated.ignored.contains(&field.name)
                && submitted.get(&field.name).is_none_or(blank)
            {
                overrides.push((field.name.clone(), None));
            }
            if field.nested.is_some()
                && let Some(items) = validated.values.get(&field.name)
            {
                overrides.push((field.name.clone(), Some(items.clone())));
            }
            if (uploads::is_upload(field) || editors::is_rich_editor(field))
                && let Some(value) = validated.values.get(&field.name)
            {
                overrides.push((field.name.clone(), Some(value.clone())));
            }
        }
        overrides
    }
}

/// Replaces the submitted values of ignored fields, so the typed input of the resource never sees them.
pub(crate) fn apply_overrides(request: &mut Request, overrides: Vec<(String, Option<Value>)>) {
    if overrides.is_empty() {
        return;
    }
    request.transform_input(move |input| {
        for (name, value) in &overrides {
            match value {
                Some(value) => input.insert(name.clone(), value.clone()),
                None => input.remove(name),
            };
        }
    });
}

/// Whether a field takes part in validation and saving.
struct Activity {
    active: bool,
    required: bool,
}

/// The outcome of a rules run: the values, the failures, and the fields that were skipped.
struct Checked {
    values: Map<String, Value>,
    errors: InvalidInput,
    ignored: Vec<String>,
    uploads: Vec<uploads::Pending>,
}

impl Checked {
    async fn commit(mut self) -> laravel::Result<Self> {
        if self.errors.is_empty() {
            uploads::commit(std::mem::take(&mut self.uploads)).await?;
        }
        Ok(self)
    }

    fn into_result(self) -> laravel::Result<Validated> {
        if self.errors.is_empty() {
            Ok(Validated {
                values: self.values,
                ignored: self.ignored,
            })
        } else {
            Err(self.errors.into())
        }
    }
}
