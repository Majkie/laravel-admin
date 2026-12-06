use std::future::Future;
use std::sync::Arc;

use laravel::db::{Builder, Condition};
use laravel::model::{Column, IntoKeys, ManyToMany, Model};
use laravel::validation::{DatabaseRules, Rule, Rules};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::create_option::CreateOption;
use crate::Form;
use crate::Span;
use crate::form::Hook;
use crate::form::KeyRule;
use crate::form::choice::{Choice, ChoiceLoader, Pivot, Scope, to_db};
use crate::form::condition::Condition as FormCondition;
use crate::form::state::FormState;
use crate::support::text::humanize;

/// A form field. Build custom field types with `Field::new("color-picker", "accent")`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub label: String,
    pub required: bool,
    pub placeholder: Option<String>,
    /// The initial value of an empty form: a create page, or an action dialog without a record value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    pub helper_text: Option<String>,
    pub props: Map<String, Value>,
    /// Shows the field only while the condition holds; the browser evaluates it, and so does the server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_when: Option<FormCondition>,
    /// Disables the field while the condition holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_when: Option<FormCondition>,
    /// Requires the field while the condition holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required_when: Option<FormCondition>,
    /// When the field asks the server about its changes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live: Option<Live>,
    /// Hidden by a [`visible_using`](Field::visible_using) closure.
    #[serde(skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Disabled by a [`disabled_using`](Field::disabled_using) closure.
    #[serde(skip_serializing_if = "is_false")]
    pub disabled: bool,
    /// How many columns of the form's grid the field takes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_span: Option<Span>,
    /// The fields of each item of a [`Repeater`], serialized as `schema`.
    #[serde(rename = "schema", skip_serializing_if = "Option::is_none")]
    pub(super) nested: Option<Box<Form>>,
    #[serde(skip)]
    pub rules: Vec<Rule>,
    /// Rules for each item of a list value, or each value of a map.
    #[serde(skip)]
    pub(super) each_rules: Vec<Rule>,
    #[serde(skip)]
    pub(super) keyed: bool,
    #[serde(skip)]
    pub(super) create_option: Option<Arc<CreateOption>>,
    #[serde(skip)]
    pub(super) source: Option<Source>,
    #[serde(skip)]
    pub(super) reactive: Reactive,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(flag: &bool) -> bool {
    !*flag
}

/// When a field asks the server about its changes, serialized as `{ on, debounce, validate }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Live {
    /// `change` asks whenever the value changes, `blur` when the user leaves the field.
    pub on: LiveTrigger,
    /// Milliseconds to wait after the last change before asking; none uses the control's default
    /// (a short wait for text inputs, none for selects and checkboxes).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debounce: Option<u32>,
    /// Whether the server validates the field's rules on this trigger, and reports the error.
    pub validate: bool,
}

impl Live {
    /// A field that only refreshes what depends on it.
    pub(super) fn implicit() -> Self {
        Self {
            on: LiveTrigger::Change,
            debounce: None,
            validate: false,
        }
    }
}

/// What makes a [`Live`] field ask the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveTrigger {
    Change,
    Blur,
}

/// The server-driven behavior of a field: closures, which the browser never sees.
#[derive(Clone, Default)]
pub(super) struct Reactive {
    pub(super) after_updated: Vec<Hook<()>>,
    pub(super) options: Option<Hook<Vec<Choice>>>,
    pub(super) visible: Option<Hook<bool>>,
    pub(super) disabled: Option<Hook<bool>>,
    pub(super) content: Option<Hook<String>>,
    pub(super) scope: Option<Scope>,
    /// The fields whose changes refresh this field's options, scope, and visibility; any change when empty.
    pub(super) reacts_to: Vec<String>,
    /// Rules that need the key of the record being edited.
    pub(super) key_rules: Vec<KeyRule>,
}

impl std::fmt::Debug for Reactive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reactive")
    }
}

/// Where a relationship field gets its options, and the join table when it holds several.
#[derive(Debug, Clone)]
pub(super) struct Source {
    pub(super) loader: ChoiceLoader,
    pub(super) preload: bool,
    pivot: Option<Pivot>,
}

impl Field {
    /// A field rendered by the frontend component registered for `kind`.
    pub fn new(kind: impl Into<String>, name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            kind: kind.into(),
            label: humanize(&name),
            name,
            required: false,
            placeholder: None,
            default: None,
            helper_text: None,
            props: Map::new(),
            visible_when: None,
            disabled_when: None,
            required_when: None,
            live: None,
            hidden: false,
            disabled: false,
            column_span: None,
            nested: None,
            rules: Vec::new(),
            each_rules: Vec::new(),
            keyed: false,
            create_option: None,
            source: None,
            reactive: Reactive::default(),
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Marks the field required, which also adds `Rule::required()`.
    #[must_use]
    pub fn required(mut self) -> Self {
        if !self.required {
            self.required = true;
            self.rules.push(Rule::required());
        }
        self
    }

    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The value the field starts with. A record's value or a `?field=value` query takes precedence.
    #[must_use]
    pub fn default(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(value.into());
        self
    }

    #[must_use]
    pub fn helper_text(mut self, text: impl Into<String>) -> Self {
        self.helper_text = Some(text.into());
        self
    }

    #[must_use]
    pub fn rule(mut self, rule: Rule) -> Self {
        self.rules.push(rule);
        self
    }

    #[must_use]
    pub fn rules(mut self, rules: impl IntoIterator<Item = Rule>) -> Self {
        self.rules.extend(rules);
        self
    }

    /// Takes `columns` columns of the form's grid (at most as many as it has).
    #[must_use]
    pub fn column_span(mut self, columns: u32) -> Self {
        self.column_span = Some(Span::Columns(columns.max(1)));
        self
    }

    /// Takes the whole row of the form's grid.
    #[must_use]
    pub fn column_span_full(mut self) -> Self {
        self.column_span = Some(Span::Full);
        self
    }

    /// Whether the value is a list: a multi-select, a checkbox list, tags, or multiple toggle buttons.
    pub(crate) fn multiple(&self) -> bool {
        self.kind == "multiselect" || self.props.get("multiple") == Some(&Value::Bool(true))
    }

    /// Adds the field's rules to `rules`. A list value checks each item against `offered`, any other
    /// value the value itself.
    pub(super) fn declare(
        &self,
        rules: Rules,
        mut field_rules: Vec<Rule>,
        offered: Option<Vec<String>>,
        required: bool,
    ) -> Rules {
        let mut each = self.each_rules.clone();
        if let Some(offered) = offered {
            if self.multiple() {
                each.push(Rule::one_of(offered));
            } else {
                field_rules.push(Rule::one_of(offered));
            }
        }
        field_rules.extend(self.bounds());
        let mut rules = rules.field(&self.name, field_rules).label(&self.name, &self.label);
        if !each.is_empty() {
            rules = rules.each_value(&self.name, each);
        }
        if self.keyed {
            rules = rules.keyed(&self.name);
        }
        if required { rules } else { rules.nullable(&self.name) }
    }

    /// A field that never travels back to the browser, such as a password.
    pub(crate) fn secret(&self) -> bool {
        self.props.get("secret") == Some(&Value::Bool(true))
    }

    /// A field that only shows something, so it has no value to validate or save.
    pub(crate) fn display(&self) -> bool {
        self.kind == "placeholder"
    }

    /// Sets a component-specific prop, sent to the frontend as `props[key]`.
    #[must_use]
    pub fn prop(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.props.insert(key.into(), value.into());
        self
    }

    fn scoped(&self, loader: ChoiceLoader) -> ChoiceLoader {
        match &self.reactive.scope {
            Some(scope) => loader.scoped(Arc::clone(scope)),
            None => loader,
        }
    }

    /// Shows the field only while `condition` holds.
    ///
    /// The browser evaluates it as the user edits, and the server again when validating: a hidden field
    /// is not validated, and its submitted value is ignored (the record keeps its stored value).
    ///
    /// ```ignore
    /// Textarea::make("reason").visible_when(field("status").eq("rejected"))
    /// ```
    #[must_use]
    pub fn visible_when(mut self, condition: FormCondition) -> Self {
        self.visible_when = Some(condition);
        self
    }

    /// Disables the field while `condition` holds. A disabled field is not validated, and its submitted
    /// value is ignored, like a hidden one.
    #[must_use]
    pub fn disabled_when(mut self, condition: FormCondition) -> Self {
        self.disabled_when = Some(condition);
        self
    }

    /// Requires the field while `condition` holds, in addition to [`required`](Self::required).
    ///
    /// ```ignore
    /// TextInput::make("reason").required_when(field("status").eq("rejected"))
    /// ```
    #[must_use]
    pub fn required_when(mut self, condition: FormCondition) -> Self {
        self.required_when = Some(condition);
        self
    }

    /// Asks the server whenever the field changes, and validates its rules there.
    ///
    /// Text inputs wait for a pause in typing; see [`live_debounced`](Self::live_debounced) to choose how
    /// long. Errors come back for this field alone.
    #[must_use]
    pub fn live(mut self) -> Self {
        self.live = Some(Live {
            on: LiveTrigger::Change,
            debounce: None,
            validate: true,
        });
        self
    }

    /// Asks the server when the user leaves the field, and validates its rules there: the right choice for
    /// checks that cost a query, such as [`unique`](Self::unique).
    #[must_use]
    pub fn live_on_blur(mut self) -> Self {
        self.live = Some(Live {
            on: LiveTrigger::Blur,
            debounce: None,
            validate: true,
        });
        self
    }

    /// [`live`](Self::live), waiting `milliseconds` after the last change before asking.
    #[must_use]
    pub fn live_debounced(mut self, milliseconds: u32) -> Self {
        self.live = Some(Live {
            on: LiveTrigger::Change,
            debounce: Some(milliseconds),
            validate: true,
        });
        self
    }

    /// Runs `update` after the user changes this field, to set other fields with
    /// [`FormState::set`] or [`FormState::clear`].
    ///
    /// The field becomes [`live`](Self::live) unless it already is, without validating on each change.
    /// Values set here are not run through other fields' own `after_state_updated`. The closure is async and takes the state by value, so
    /// it needs no `Box::pin`:
    ///
    /// ```ignore
    /// TextInput::make("title").after_state_updated(|state| async move {
    ///     if state.string("slug") == slugify(&state.old::<String>("title").unwrap_or_default()) {
    ///         state.set("slug", slugify(&state.string("title")));
    ///     }
    ///     Ok(())
    /// })
    /// ```
    #[must_use]
    pub fn after_state_updated<F, Fut>(mut self, update: F) -> Self
    where
        F: Fn(FormState) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        self.reactive
            .after_updated
            .push(Arc::new(move |state| Box::pin(update(state))));
        if self.live.is_none() {
            self.live = Some(Live::implicit());
        }
        self
    }

    /// Hides the field when `visible` resolves to false, for what a [`visible_when`](Self::visible_when)
    /// condition cannot express, such as a permission or a query. It runs when the form loads, when a field
    /// it [`reacts_to`](Self::reacts_to) changes, and when the form is validated, where a hidden field is
    /// ignored like one hidden by a condition.
    ///
    /// ```ignore
    /// Select::make("author_id").visible_using(|state| async move {
    ///     Ok(state.request().can(PostPolicy::assign, &Post::default()).await?)
    /// })
    /// ```
    #[must_use]
    pub fn visible_using<F, Fut>(mut self, visible: F) -> Self
    where
        F: Fn(FormState) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<bool>> + Send + 'static,
    {
        self.reactive.visible = Some(Arc::new(move |state| Box::pin(visible(state))));
        self
    }

    /// Disables the field when `disabled` resolves to true; see [`visible_using`](Self::visible_using).
    #[must_use]
    pub fn disabled_using<F, Fut>(mut self, disabled: F) -> Self
    where
        F: Fn(FormState) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<bool>> + Send + 'static,
    {
        self.reactive.disabled = Some(Arc::new(move |state| Box::pin(disabled(state))));
        self
    }

    /// Re-runs this field's server-driven closures ([`options_using`](Select::options_using),
    /// [`visible_using`](Self::visible_using), [`disabled_using`](Self::disabled_using)) only when one of
    /// `fields` changes, instead of on every live change. Those fields become [`live`](Self::live).
    #[must_use]
    pub fn reacts_to(mut self, fields: impl FieldNames) -> Self {
        self.reactive.reacts_to.extend(fields.names());
        self
    }

    /// Requires the value to be unique in the model's column, ignoring the record being edited.
    ///
    /// The field becomes [`live_on_blur`](Self::live_on_blur) unless it is already live, so "already taken"
    /// shows up when the user leaves the field, not when they save. The check runs the same rule on submit.
    ///
    /// ```ignore
    /// TextInput::make("slug").unique(Post::slug)
    /// ```
    #[must_use]
    pub fn unique<M, C>(self, column: Column<M, C>) -> Self
    where
        M: Model,
        C: DeserializeOwned + Into<laravel::db::Value<'static>> + 'static,
        Column<M, C>: Copy + Send + Sync + 'static,
    {
        self.unique_where(column, true)
    }

    #[must_use]
    pub fn unique_across_tenants<M, C>(self, column: Column<M, C>) -> Self
    where
        M: Model,
        C: DeserializeOwned + Into<laravel::db::Value<'static>> + 'static,
        Column<M, C>: Copy + Send + Sync + 'static,
    {
        self.unique_where(column, false)
    }

    /// Unique across every tenant's rows, not only the current tenant's.
    #[must_use]
    pub fn unique_without_tenant_scope<M, C>(self, column: Column<M, C>) -> Self
    where
        M: Model,
        C: DeserializeOwned + Into<laravel::db::Value<'static>> + 'static,
        Column<M, C>: Copy + Send + Sync + 'static,
    {
        self.unique_where(column, false)
    }

    fn unique_where<M, C>(mut self, column: Column<M, C>, per_tenant: bool) -> Self
    where
        M: Model,
        C: DeserializeOwned + Into<laravel::db::Value<'static>> + 'static,
        Column<M, C>: Copy + Send + Sync + 'static,
    {
        self.reactive.key_rules.push(Arc::new(move |key| {
            let rule = if per_tenant {
                crate::tenancy::unique(column)
            } else {
                Rule::unique(column)
            };
            let rule = rule.ignore_column(M::META.key.name());
            match key {
                Some(key) => rule.ignore(to_db(key)).into(),
                None => rule.into(),
            }
        }));
        if self.live.is_none() {
            self.live = Some(Live {
                on: LiveTrigger::Blur,
                debounce: None,
                validate: true,
            });
        }
        self
    }

    /// Scopes a relationship field's rows by the form's other values, which `fields` names.
    pub(super) fn depends_on<F, Fut>(mut self, fields: impl FieldNames, scope: F) -> Self
    where
        F: Fn(Builder, FormState) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Builder>> + Send + 'static,
    {
        let scope: Scope = Arc::new(move |query, state| Box::pin(scope(query, state)));
        self.reactive.reacts_to.extend(fields.names());
        if let Some(source) = &mut self.source {
            source.loader = source.loader.clone().scoped(Arc::clone(&scope));
        }
        self.reactive.scope = Some(scope);
        self
    }

    pub(super) fn options_using<V, L, F, Fut>(mut self, options: F) -> Self
    where
        V: Into<Value>,
        L: Into<String>,
        F: Fn(FormState) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Vec<(V, L)>>> + Send + 'static,
    {
        self.reactive.options = Some(Arc::new(move |state| {
            let options = options(state);
            Box::pin(async move { Ok(Choice::list(options.await?)) })
        }));
        self
    }

    pub(super) fn options<V: Into<Value>, L: Into<String>>(self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        let options = serde_json::to_value(Choice::list(options)).unwrap_or_default();
        self.prop("options", options)
    }

    pub(super) fn relationship<P: Model + Serialize>(mut self, label: &str) -> Self {
        self.source = Some(Source {
            loader: self.scoped(ChoiceLoader::new::<P>(label)),
            preload: false,
            pivot: None,
        });
        self.prop("options", Vec::<Value>::new())
    }

    pub(super) fn many_to_many<P: Model, N: Model, F>(mut self, relation: F, label: &str) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        self.source = Some(Source {
            loader: self.scoped(ChoiceLoader::new::<N>(label)),
            preload: false,
            pivot: Some(Pivot::new(relation)),
        });
        self.prop("options", Vec::<Value>::new())
    }

    pub(super) fn preload(mut self) -> Self {
        if let Some(source) = &mut self.source {
            source.preload = true;
        }
        self
    }

    /// Offers, and accepts, only the related rows that match `condition`.
    pub(super) fn only(mut self, condition: Condition) -> Self {
        if let Some(source) = &mut self.source {
            source.loader = source.loader.clone().only(condition);
        }
        self
    }

    /// Offers the rows of every tenant, for a model the panel scopes to the current tenant.
    pub(super) fn without_tenant_scope(mut self) -> Self {
        if let Some(source) = &mut self.source {
            source.loader = source.loader.clone().without_tenant_scope();
        }
        self
    }

    pub(super) fn pivot(&self) -> Option<&Pivot> {
        self.source.as_ref()?.pivot.as_ref()
    }

    pub(crate) fn traits(&self) -> FieldTraits<'_> {
        FieldTraits {
            related_table: self.source.as_ref().map(|source| source.loader.table()),
            to_many: self.pivot().is_some(),
            each_rules: &self.each_rules,
            nested: self.nested.as_deref(),
            computed_options: self.reactive.options.is_some(),
        }
    }
}

pub(crate) struct FieldTraits<'a> {
    pub related_table: Option<&'a str>,
    pub to_many: bool,
    pub each_rules: &'a [Rule],
    pub nested: Option<&'a Form>,
    pub computed_options: bool,
}

/// One field name, or several: what [`Field::reacts_to`] and [`Select::depends_on`] take.
pub trait FieldNames {
    fn names(self) -> Vec<String>;
}

impl FieldNames for &str {
    fn names(self) -> Vec<String> {
        vec![self.to_owned()]
    }
}

impl FieldNames for String {
    fn names(self) -> Vec<String> {
        vec![self]
    }
}

impl<S: Into<String>, const N: usize> FieldNames for [S; N] {
    fn names(self) -> Vec<String> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<S: Into<String>> FieldNames for Vec<S> {
    fn names(self) -> Vec<String> {
        self.into_iter().map(Into::into).collect()
    }
}

/// The keys a value selects: the items of a list, a single key, or none.
pub(super) fn selected(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(keys)) => keys.clone(),
        Some(value) if !blank(value) => vec![value.clone()],
        _ => Vec::new(),
    }
}

pub(super) fn blank(value: &Value) -> bool {
    matches!(value, Value::Null) || matches!(value, Value::String(text) if text.is_empty())
}

macro_rules! field_builder {
    ($name:ident) => {
        impl $name {
            #[must_use]
            pub fn label(self, label: impl Into<String>) -> Self {
                Self(self.0.label(label))
            }

            /// Marks the field required, which also adds `Rule::required()`.
            #[must_use]
            pub fn required(self) -> Self {
                Self(self.0.required())
            }

            #[must_use]
            pub fn placeholder(self, placeholder: impl Into<String>) -> Self {
                Self(self.0.placeholder(placeholder))
            }

            /// The value the field starts with. A record's value or a `?field=value` query takes precedence.
            #[must_use]
            pub fn default(self, value: impl Into<Value>) -> Self {
                Self(self.0.default(value))
            }

            #[must_use]
            pub fn helper_text(self, text: impl Into<String>) -> Self {
                Self(self.0.helper_text(text))
            }

            #[must_use]
            pub fn rule(self, rule: Rule) -> Self {
                Self(self.0.rule(rule))
            }

            /// Takes `columns` columns of the form's grid; see [`Field::column_span`].
            #[must_use]
            pub fn column_span(self, columns: u32) -> Self {
                Self(self.0.column_span(columns))
            }

            /// Takes the whole row of the form's grid; see [`Field::column_span_full`].
            #[must_use]
            pub fn column_span_full(self) -> Self {
                Self(self.0.column_span_full())
            }

            #[must_use]
            pub fn rules(self, rules: impl IntoIterator<Item = Rule>) -> Self {
                Self(self.0.rules(rules))
            }

            /// Shows the field only while `condition` holds; see [`Field::visible_when`].
            #[must_use]
            pub fn visible_when(self, condition: FormCondition) -> Self {
                Self(self.0.visible_when(condition))
            }

            /// Disables the field while `condition` holds; see [`Field::disabled_when`].
            #[must_use]
            pub fn disabled_when(self, condition: FormCondition) -> Self {
                Self(self.0.disabled_when(condition))
            }

            /// Requires the field while `condition` holds; see [`Field::required_when`].
            #[must_use]
            pub fn required_when(self, condition: FormCondition) -> Self {
                Self(self.0.required_when(condition))
            }

            /// Asks the server whenever the field changes; see [`Field::live`].
            #[must_use]
            pub fn live(self) -> Self {
                Self(self.0.live())
            }

            /// Asks the server when the user leaves the field; see [`Field::live_on_blur`].
            #[must_use]
            pub fn live_on_blur(self) -> Self {
                Self(self.0.live_on_blur())
            }

            /// [`live`](Self::live) after a pause of `milliseconds`; see [`Field::live_debounced`].
            #[must_use]
            pub fn live_debounced(self, milliseconds: u32) -> Self {
                Self(self.0.live_debounced(milliseconds))
            }

            /// Runs `update` after the user changes the field; see [`Field::after_state_updated`].
            #[must_use]
            pub fn after_state_updated<F, Fut>(self, update: F) -> Self
            where
                F: Fn(FormState) -> Fut + Send + Sync + 'static,
                Fut: Future<Output = laravel::Result<()>> + Send + 'static,
            {
                Self(self.0.after_state_updated(update))
            }

            /// Hides the field when `visible` resolves to false; see [`Field::visible_using`].
            #[must_use]
            pub fn visible_using<F, Fut>(self, visible: F) -> Self
            where
                F: Fn(FormState) -> Fut + Send + Sync + 'static,
                Fut: Future<Output = laravel::Result<bool>> + Send + 'static,
            {
                Self(self.0.visible_using(visible))
            }

            /// Disables the field when `disabled` resolves to true; see [`Field::disabled_using`].
            #[must_use]
            pub fn disabled_using<F, Fut>(self, disabled: F) -> Self
            where
                F: Fn(FormState) -> Fut + Send + Sync + 'static,
                Fut: Future<Output = laravel::Result<bool>> + Send + 'static,
            {
                Self(self.0.disabled_using(disabled))
            }

            /// Re-runs the field's server-driven closures only when `fields` change; see [`Field::reacts_to`].
            #[must_use]
            pub fn reacts_to(self, fields: impl FieldNames) -> Self {
                Self(self.0.reacts_to(fields))
            }

            /// Requires a value no other row has, checked on blur; see [`Field::unique`].
            #[must_use]
            pub fn unique<M, C>(self, column: Column<M, C>) -> Self
            where
                M: Model,
                C: DeserializeOwned + Into<laravel::db::Value<'static>> + 'static,
                Column<M, C>: Copy + Send + Sync + 'static,
            {
                Self(self.0.unique(column))
            }

            #[must_use]
            pub fn unique_across_tenants<M, C>(self, column: Column<M, C>) -> Self
            where
                M: Model,
                C: DeserializeOwned + Into<laravel::db::Value<'static>> + 'static,
                Column<M, C>: Copy + Send + Sync + 'static,
            {
                Self(self.0.unique_across_tenants(column))
            }

            /// Unique across every tenant's rows, not only the current tenant's.
            #[must_use]
            pub fn unique_without_tenant_scope<M, C>(self, column: Column<M, C>) -> Self
            where
                M: Model,
                C: DeserializeOwned + Into<laravel::db::Value<'static>> + 'static,
                Column<M, C>: Copy + Send + Sync + 'static,
            {
                Self(self.0.unique_across_tenants(column))
            }
        }

        impl From<$name> for Field {
            fn from(field: $name) -> Self {
                field.0
            }
        }

        impl From<$name> for Component {
            fn from(field: $name) -> Self {
                Self::Field(Box::new(field.0))
            }
        }
    };
}

pub(crate) use field_builder;
