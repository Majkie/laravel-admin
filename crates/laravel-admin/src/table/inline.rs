//! Columns that edit a record in place, and the per-row values columns compute from the record.
//!
//! An editable column ([`ToggleColumn`](crate::ToggleColumn), [`CheckboxColumn`](crate::CheckboxColumn),
//! [`SelectColumn`](crate::SelectColumn), [`TextInputColumn`](crate::TextInputColumn)) posts `{ key, value }`
//! to its table's actions endpoint as the action `column:{name}`, so it works wherever a table does: on a
//! resource's index, in a relation's table, and in a nested resource. The record is looked up in the table's
//! own scope, which is the lookup of the bulk actions, so a row the table does not list answers 404.

use std::any::{Any, TypeId};
use std::fmt;
use std::sync::Arc;

use laravel::db::Values;
use laravel::http::Request;
use laravel::model::Model;
use laravel::prelude::Redirect;
use laravel::validation::{InvalidInput, Rule, Rules, ValidationError};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::action::load;
use crate::form::choice::{has_column, record, to_db};
use crate::resource::BoxFuture;
use crate::table::{Column, Table};

type RecordCheck = Arc<dyn for<'a> Fn(&'a Request, &'a dyn Any) -> BoxFuture<'a, laravel::Result<bool>> + Send + Sync>;
type Predicate = Arc<dyn Fn(&dyn Any) -> bool + Send + Sync>;
type Text = Arc<dyn Fn(&dyn Any) -> Option<String> + Send + Sync>;

/// What an editable column accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Bool,
    Any,
}

/// How an editable column validates and authorizes an edit.
#[derive(Clone)]
pub(crate) struct Inline {
    kind: Kind,
    rules: Vec<Rule>,
    required: bool,
    checks: Vec<RecordCheck>,
    disabled: Option<Predicate>,
    model: Option<TypeId>,
}

impl fmt::Debug for Inline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Inline")
    }
}

impl Inline {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            rules: Vec::new(),
            required: false,
            checks: Vec::new(),
            disabled: None,
            model: None,
        }
    }

    pub fn rule(&mut self, rule: Rule) {
        self.rules.push(rule);
    }

    pub fn require(&mut self) {
        if !self.required {
            self.required = true;
            self.rules.push(Rule::required());
        }
    }

    fn bind<M: Model>(&mut self, column: &str) {
        let model = TypeId::of::<M>();
        assert!(
            self.model.is_none_or(|bound| bound == model),
            "the column `{column}` is given closures for two different models"
        );
        self.model = Some(model);
    }

    pub fn authorize<M, F>(&mut self, column: &str, check: F)
    where
        M: Model,
        F: for<'a> Fn(&'a Request, &'a M) -> BoxFuture<'a, laravel::Result<bool>> + Send + Sync + 'static,
    {
        self.bind::<M>(column);
        self.checks
            .push(Arc::new(move |request, model| match model.downcast_ref::<M>() {
                Some(model) => check(request, model),
                None => Box::pin(async { Ok(false) }),
            }));
    }

    pub fn disable_when<M: Model>(&mut self, column: &str, disabled: impl Fn(&M) -> bool + Send + Sync + 'static) {
        self.bind::<M>(column);
        let previous = self.disabled.take();
        self.disabled = Some(Arc::new(move |model| {
            previous.as_ref().is_some_and(|previous| previous(model)) || model.downcast_ref::<M>().is_none_or(&disabled)
        }));
    }

    /// Whether the request may edit the record's cell: every check passes and nothing disables it.
    async fn allows<M: Model>(&self, request: &Request, model: &M) -> laravel::Result<bool> {
        if self.disabled.as_ref().is_some_and(|disabled| disabled(model)) {
            return Ok(false);
        }
        for check in &self.checks {
            if !check(request, model).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Values a column computes from the record for its cell.
#[derive(Clone, Default)]
pub(crate) struct Hooks {
    description: Option<Text>,
    url: Option<Text>,
    model: Option<TypeId>,
}

impl fmt::Debug for Hooks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Hooks")
    }
}

impl Hooks {
    fn bind<M: Model>(&mut self, column: &str) {
        let model = TypeId::of::<M>();
        assert!(
            self.model.is_none_or(|bound| bound == model),
            "the column `{column}` is given closures for two different models"
        );
        self.model = Some(model);
    }

    pub fn description<M: Model>(&mut self, column: &str, text: impl Fn(&M) -> Option<String> + Send + Sync + 'static) {
        self.bind::<M>(column);
        self.description = Some(Arc::new(move |model| model.downcast_ref::<M>().and_then(&text)));
    }

    pub fn url<M: Model>(&mut self, column: &str, text: impl Fn(&M) -> Option<String> + Send + Sync + 'static) {
        self.bind::<M>(column);
        self.url = Some(Arc::new(move |model| model.downcast_ref::<M>().and_then(&text)));
    }

    pub fn is_empty(&self) -> bool {
        self.description.is_none() && self.url.is_none()
    }

    pub fn bound_to<M: Model>(&self) -> bool {
        self.model.is_none_or(|bound| bound == TypeId::of::<M>())
    }
}

/// What a row adds to a column's cell: `{ disabled, description, url }`, without the keys that do not apply.
#[derive(Debug, Default, Serialize)]
pub struct CellMeta {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    disabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

impl CellMeta {
    fn is_empty(&self) -> bool {
        !self.disabled && self.description.is_none() && self.url.is_none()
    }
}

/// The meta of each column of `model`'s row that has any, by column name.
pub(crate) async fn row_meta<M: Model>(
    columns: &[Column],
    request: &Request,
    model: &M,
) -> laravel::Result<std::collections::BTreeMap<String, CellMeta>> {
    let mut meta = std::collections::BTreeMap::new();
    for column in columns {
        let mut cell = CellMeta::default();
        if let Some(inline) = &column.inline {
            cell.disabled = !inline.allows(request, model).await?;
        }
        cell.description = column.hooks.description.as_ref().and_then(|text| text(model));
        cell.url = column.hooks.url.as_ref().and_then(|text| text(model));
        if !cell.is_empty() {
            meta.insert(column.name.clone(), cell);
        }
    }
    Ok(meta)
}

/// Saves `{ "key": .., "value": .. }` to the editable column `name` of the table's record.
///
/// The record is the table's own row (404 when it is not one), the request must pass the column's
/// authorization and the cell must not be disabled (403), and the value is validated with the column's rules
/// (a validation failure under the column's name). Answers with a redirect back, like an action.
pub(crate) async fn update<M: Model + Serialize>(
    table: &Table,
    name: &str,
    request: &Request,
) -> laravel::Result<Redirect> {
    let input: Map<String, Value> = request.parse()?;
    let column = table
        .columns
        .iter()
        .find(|column| column.name == name && column.inline.is_some())
        .ok_or_else(|| laravel::abort(404))?;
    let inline = column.inline.as_ref().ok_or_else(|| laravel::abort(404))?;
    assert!(
        inline.model.is_none_or(|bound| bound == TypeId::of::<M>()),
        "the column `{name}` takes a different model than the table loads"
    );
    if !has_column::<M>(name) {
        return Err(laravel::abort(404));
    }
    let key = input.get("key").ok_or_else(|| laravel::abort(422))?;
    let (models, _) = load::<M>(table, std::slice::from_ref(key)).await?;
    let model = models.into_iter().next().ok_or_else(|| laravel::abort(404))?;
    if !inline.allows(request, &model).await? {
        return Err(laravel::abort(403));
    }

    let value = input.get("value").cloned().unwrap_or(Value::Null);
    let value = valid(inline, column, &value).await?;
    let nullable = !M::META
        .columns
        .iter()
        .any(|stored| stored.name == name && stored.required);
    let value = match value {
        Value::String(text) if text.is_empty() && nullable => Value::Null,
        value => value,
    };

    let key = M::META.key.name();
    let id = record(&model).get(key).cloned().unwrap_or(Value::Null);
    table
        .scoped_query::<M>()
        .filter(laravel::db::col(key).eq(to_db(&id)))
        .update_values(Values::new().set(name, to_db(&value)))
        .await?;
    Ok(Redirect::back())
}

/// The value, when it passes the column's type and rules.
async fn valid(inline: &Inline, column: &Column, value: &Value) -> laravel::Result<Value> {
    let name = column.name.as_str();
    if inline.kind == Kind::Bool && !value.is_boolean() {
        let message = crate::i18n::lang::trans_with("validation.boolean", [("label", column.label.to_lowercase())]);
        return Err(InvalidInput::new().with(name, message).into());
    }
    let rules = Rules::new()
        .field(name, inline.rules.clone())
        .label(name, &column.label);
    let rules = if inline.required { rules } else { rules.nullable(name) };
    let input = Map::from_iter([(name.to_owned(), value.clone())]);
    match rules.validate(&input).await {
        Ok(()) => Ok(value.clone()),
        Err(ValidationError::Invalid(errors)) => Err(errors.into()),
        Err(failure) => Err(failure.into()),
    }
}
