//! Shared helpers for options, relationships, and dynamic column access.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::db::{self, AnyRow, Builder, Condition, Decode, Value as Db, col};
use laravel::model::{IntoKeys, ManyToMany, Model, Relation};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::form::state::FormState;

pub(crate) type BoxFuture<T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send>>;

/// Narrows the rows a relationship field offers by the form's other values.
pub(crate) type Scope = Arc<dyn Fn(Builder, FormState) -> BoxFuture<Builder> + Send + Sync>;

/// A selectable value and its label, serialized as `{ value, label }`.
#[derive(Debug, Clone, Serialize)]
pub struct Choice {
    pub value: Value,
    pub label: String,
}

impl Choice {
    pub(crate) fn list<V: Into<Value>, L: Into<String>>(choices: impl IntoIterator<Item = (V, L)>) -> Vec<Self> {
        choices
            .into_iter()
            .map(|(value, label)| Self {
                value: value.into(),
                label: label.into(),
            })
            .collect()
    }
}

/// How many options a search returns at most.
pub(crate) const OPTION_LIMIT: u64 = 25;

/// A page of options for a search, serialized as `{ options, hasMore }`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionsPage {
    pub options: Vec<Choice>,
    /// True when more rows match than the page holds, so the user should narrow the search.
    pub has_more: bool,
}

/// Reads the options of a related model: only its key and label columns, since decoding and serializing
/// whole models would cost more than the query itself.
#[derive(Clone)]
pub(crate) struct ChoiceLoader {
    table: String,
    connection: Option<String>,
    key: String,
    /// The label column, or none when the model has no such column and options are labelled by key.
    label: Option<String>,
    /// Turns a submitted key into the key's own JSON type, or none when it cannot be a key of the model.
    normalize: fn(&Value) -> Option<Value>,
    /// Applied to every query that has a form state to apply it with.
    scope: Option<Scope>,
    /// Limits every read to the rows that match, such as the records not linked yet.
    only: Option<Condition>,
    /// Whether the rows are limited to the panel's current tenant, when their table is tenant data.
    tenant_scoped: bool,
}

impl ChoiceLoader {
    pub fn new<P: Model>(label: impl Into<String>) -> Self {
        let label = label.into();
        Self {
            table: P::META.table.to_owned(),
            connection: P::META.connection.map(str::to_owned),
            key: P::META.key.name().to_owned(),
            label: has_column::<P>(&label).then_some(label),
            normalize: normalize_key::<P>,
            scope: None,
            only: None,
            tenant_scoped: true,
        }
    }

    pub(crate) fn tenant_table(&self) -> Option<&str> {
        self.tenant_scoped.then_some(self.table.as_str())
    }

    /// Offers the rows of every tenant, for a model a tenant panel scopes but this field must not follow.
    pub fn without_tenant_scope(mut self) -> Self {
        self.tenant_scoped = false;
        self
    }

    /// Reads only the rows that match `condition`; keys of other rows are unknown to `find`.
    pub fn only(mut self, condition: Condition) -> Self {
        self.only = Some(condition);
        self
    }

    pub fn scoped(mut self, scope: Scope) -> Self {
        self.scope = Some(scope);
        self
    }

    fn query(&self) -> laravel::Result<Builder> {
        query_table(&self.table, self.connection.as_deref())
    }

    pub(crate) fn table(&self) -> &str {
        &self.table
    }

    fn label_column(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.key)
    }

    /// The key and label of every row, narrowed by the scope when there is a `state` to scope with.
    async fn rows(&self, state: Option<&FormState>) -> laravel::Result<Builder> {
        let query = self.query()?;
        let tenant = self
            .tenant_scoped
            .then(|| crate::tenancy::table_condition(&self.table))
            .flatten();
        let query = match tenant {
            Some(condition) => query.filter(condition),
            None => query,
        };
        let query = match &self.only {
            Some(condition) => query.filter(condition.clone()),
            None => query,
        };
        let rows = query
            .select([self.key.as_str(), self.label_column()])
            .order_by(col(self.label_column()).asc())
            .order_by(col(&self.key).asc());
        match (&self.scope, state) {
            (Some(scope), Some(state)) => scope(rows, state.clone()).await,
            _ => Ok(rows),
        }
    }

    /// Every row, for a select small enough to ship whole.
    pub async fn all(&self) -> laravel::Result<Vec<Choice>> {
        self.all_in(None).await
    }

    /// [`all`](Self::all), scoped by the form's `state`.
    pub async fn all_in(&self, state: Option<&FormState>) -> laravel::Result<Vec<Choice>> {
        Ok(choices(self.rows(state).await?.get::<(Scalar, Scalar)>().await?))
    }

    /// The first rows whose label contains `term`, by label.
    pub async fn search(&self, term: &str, limit: u64) -> laravel::Result<OptionsPage> {
        self.search_in(term, limit, None).await
    }

    /// [`search`](Self::search), scoped by the form's `state`.
    pub async fn search_in(&self, term: &str, limit: u64, state: Option<&FormState>) -> laravel::Result<OptionsPage> {
        let term = term.trim();
        let mut query = self.rows(state).await?;
        if !term.is_empty() {
            query = query.filter(col(self.label_column()).contains(term));
        }
        let mut options = choices(query.limit(limit + 1).get::<(Scalar, Scalar)>().await?);
        let has_more = options.len() as u64 > limit;
        options.truncate(limit as usize);
        Ok(OptionsPage { options, has_more })
    }

    /// The rows with these keys, with one query. Keys that are not keys of the model match nothing.
    pub async fn find(&self, keys: &[Value]) -> laravel::Result<Vec<Choice>> {
        self.find_in(keys, None).await
    }

    /// [`find`](Self::find), scoped by the form's `state`.
    pub async fn find_in(&self, keys: &[Value], state: Option<&FormState>) -> laravel::Result<Vec<Choice>> {
        let keys = self.keys(keys);
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let rows = self.rows(state).await?.filter(col(&self.key).is_in(keys));
        Ok(choices(rows.get::<(Scalar, Scalar)>().await?))
    }

    /// The key in its own JSON type, if it can be a key of the model.
    pub fn normalize(&self, key: &Value) -> Option<Value> {
        (self.normalize)(key)
    }

    fn keys(&self, keys: &[Value]) -> Vec<Db<'static>> {
        keys.iter()
            .filter_map(|key| self.normalize(key))
            .map(|key| to_db(&key))
            .collect()
    }
}

impl fmt::Debug for ChoiceLoader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChoiceLoader")
    }
}

fn choices(rows: Vec<(Scalar, Scalar)>) -> Vec<Choice> {
    rows.into_iter()
        .map(|(value, label)| Choice {
            value: value.0,
            label: text(&label.0),
        })
        .collect()
}

pub(crate) fn normalize_key<P: Model>(key: &Value) -> Option<Value> {
    let key: P::Key = match key {
        Value::String(text) => serde_json::from_str(text).or_else(|_| serde_json::from_value(key.clone())),
        other => serde_json::from_value(other.clone()),
    }
    .ok()?;
    serde_json::to_value(key).ok()
}

/// The search term of the request's `?search=` parameter.
pub(crate) fn search_term(request: &laravel::http::Request) -> String {
    let query = request.uri().query().unwrap_or_default();
    form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == "search")
        .map(|(_, term)| term.into_owned())
        .unwrap_or_default()
}

/// The keys of the request's repeated `?ids=` parameter, or none when it has none. At most 100 are read.
pub(crate) fn ids_param(request: &laravel::http::Request) -> Option<Vec<Value>> {
    let query = request.uri().query().unwrap_or_default();
    let ids: Vec<Value> = form_urlencoded::parse(query.as_bytes())
        .filter(|(key, _)| key == "ids" || key == "ids[]")
        .take(100)
        .map(|(_, id)| Value::String(id.into_owned()))
        .collect();
    (!ids.is_empty()).then_some(ids)
}

/// The form values of the request's `?state={json}` parameter, empty when it is missing or not an object.
pub(crate) fn state_param(request: &laravel::http::Request) -> Map<String, Value> {
    let query = request.uri().query().unwrap_or_default();
    form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == "state")
        .and_then(|(_, state)| serde_json::from_str(&state).ok())
        .unwrap_or_default()
}

/// Replaces a parent's links with keys, for a parent whose type only the relation knows.
type SyncKeys = dyn Fn(&(dyn Any + Send + Sync), Vec<Value>) -> BoxFuture<()> + Send + Sync;

fn downcast<P: Model>(parent: &(dyn Any + Send + Sync)) -> P {
    parent
        .downcast_ref::<P>()
        .expect("the relation belongs to the model it is used for")
        .clone()
}

fn related_keys<N: Model>(keys: Vec<Value>) -> laravel::Result<Vec<N::Key>> {
    Ok(keys
        .into_iter()
        .map(serde_json::from_value)
        .collect::<Result<Vec<N::Key>, _>>()?)
}

/// The join table of a many-to-many relation, read from the relation itself.
#[derive(Clone)]
pub(crate) struct Pivot {
    table: String,
    parent_column: String,
    related_column: String,
    connection: Option<String>,
    parent: TypeId,
    sync: Arc<SyncKeys>,
    attach: Arc<SyncKeys>,
    detach: Arc<SyncKeys>,
}

impl fmt::Debug for Pivot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pivot").field("table", &self.table).finish()
    }
}

impl Pivot {
    /// The join table of `relation`, such as `Post::tags`.
    pub fn new<P: Model, N: Model, F>(relation: F) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        let join = <F as Relation<P>>::__relation(relation)
            .join_table()
            .expect("a many-to-many relation has a join table");
        Self {
            table: join.table.to_owned(),
            parent_column: join.parent_column.to_owned(),
            related_column: join.related_column.to_owned(),
            connection: P::META.connection.map(str::to_owned),
            parent: TypeId::of::<P>(),
            sync: Arc::new(move |parent, keys| {
                let parent = downcast::<P>(parent);
                Box::pin(async move {
                    relation(&parent).sync(related_keys::<N>(keys)?).await?;
                    Ok(())
                })
            }),
            attach: Arc::new(move |parent, keys| {
                let parent = downcast::<P>(parent);
                Box::pin(async move {
                    relation(&parent).attach(related_keys::<N>(keys)?).await?;
                    Ok(())
                })
            }),
            detach: Arc::new(move |parent, keys| {
                let parent = downcast::<P>(parent);
                Box::pin(async move {
                    relation(&parent).detach(related_keys::<N>(keys)?).await?;
                    Ok(())
                })
            }),
        }
    }

    pub fn parent_type(&self) -> TypeId {
        self.parent
    }

    /// Replaces the parent's links with `keys`, which must be keys of the related model.
    pub async fn sync(&self, parent: &(dyn Any + Send + Sync), keys: Vec<Value>) -> laravel::Result<()> {
        (self.sync)(parent, keys).await
    }

    /// Links the parent to `keys`, which must be keys of the related model that are not linked yet.
    pub async fn attach(&self, parent: &(dyn Any + Send + Sync), keys: Vec<Value>) -> laravel::Result<()> {
        (self.attach)(parent, keys).await
    }

    /// Unlinks the parent from `keys`, leaving the related rows themselves.
    pub async fn detach(&self, parent: &(dyn Any + Send + Sync), keys: Vec<Value>) -> laravel::Result<()> {
        (self.detach)(parent, keys).await
    }

    /// The related keys linked to the parent, as a subquery.
    pub fn related_of(&self, parent: &Value) -> Builder {
        db::table(self.table.as_str())
            .select([self.related_column.as_str()])
            .filter(col(&self.parent_column).eq(to_db(parent)))
    }

    /// `parent_key IN (parents linked to any of the related keys)`.
    pub fn parents_with(&self, parent_key: &str, related: Vec<Db<'static>>) -> Condition {
        let linked = db::table(self.table.as_str())
            .select([self.parent_column.as_str()])
            .filter(col(&self.related_column).is_in(related));
        col(parent_key).is_in(linked)
    }

    /// `parent_key IN (parents linked to any related row)`.
    pub fn has_any(&self, parent_key: &str) -> Condition {
        col(parent_key).is_in(db::table(self.table.as_str()).select([self.parent_column.as_str()]))
    }

    /// The keys of the related rows linked to the parent.
    pub async fn related_keys(&self, parent: &Value) -> laravel::Result<Vec<Value>> {
        let rows = query_table(&self.table, self.connection.as_deref())?
            .select([self.related_column.as_str()])
            .filter(col(&self.parent_column).eq(to_db(parent)))
            .order_by(col(&self.related_column).asc())
            .get::<(Scalar,)>()
            .await?;
        Ok(rows.into_iter().map(|(key,)| key.0).collect())
    }
}

/// Loads the related labels of a page of rows through a join table, for a many-to-many column.
#[derive(Clone)]
pub(crate) struct LabelsLoader {
    pivot: Pivot,
    table: String,
    key: String,
    label: Option<String>,
}

impl LabelsLoader {
    pub fn new<P: Model, N: Model, F>(relation: F, label: &str) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        Self {
            pivot: Pivot::new(relation),
            table: N::META.table.to_owned(),
            key: N::META.key.name().to_owned(),
            label: has_column::<N>(label).then(|| label.to_owned()),
        }
    }

    /// Maps each parent key (as JSON text) to the labels of its related rows, with one query.
    pub async fn load(&self, parents: Vec<Value>) -> laravel::Result<HashMap<String, Vec<String>>> {
        if parents.is_empty() {
            return Ok(HashMap::new());
        }
        let pivot = &self.pivot;
        let label = format!("{}.{}", self.table, self.label.as_deref().unwrap_or(&self.key));
        let parent = format!("{}.{}", pivot.table, pivot.parent_column);
        let rows = query_table(&pivot.table, pivot.connection.as_deref())?
            .select([parent.as_str(), label.as_str()])
            .join(
                self.table.as_str(),
                col(format!("{}.{}", self.table, self.key))
                    .eq(col(format!("{}.{}", pivot.table, pivot.related_column))),
            )
            .filter(col(&parent).is_in(parents.iter().map(to_db).collect::<Vec<_>>()))
            .filter(crate::tenancy::table_condition(&self.table))
            .order_by(col(&label).asc())
            .get::<(Scalar, Scalar)>()
            .await?;
        let mut labels: HashMap<String, Vec<String>> = HashMap::new();
        for (parent, label) in rows {
            labels.entry(parent.0.to_string()).or_default().push(text(&label.0));
        }
        Ok(labels)
    }
}

impl fmt::Debug for LabelsLoader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LabelsLoader")
    }
}

/// Loads the labels of the parents for a page of rows with one query.
type ParentLabels = HashMap<String, Value>;

/// The parent model behind a belongs-to column: loads labels and builds the subqueries that search and
/// sort by them.
#[derive(Clone)]
pub(crate) struct ParentLoader {
    load: Arc<dyn Fn(Vec<Value>) -> BoxFuture<ParentLabels> + Send + Sync>,
    table: String,
    key: String,
    label: String,
    /// False when the label is not a column of the parent, so it cannot be searched or sorted.
    label_known: bool,
}

impl ParentLoader {
    pub fn new<P: Model + Serialize>(label: impl Into<String>) -> Self {
        let label = label.into();
        let loaded = label.clone();
        Self {
            load: Arc::new(move |keys| Box::pin(load_parents::<P>(keys, loaded.clone()))),
            table: P::META.table.to_owned(),
            key: P::META.key.name().to_owned(),
            label_known: has_column::<P>(&label),
            label,
        }
    }

    /// Maps each parent key (as JSON text) to the parent's label.
    pub async fn load(&self, keys: Vec<Value>) -> laravel::Result<ParentLabels> {
        if keys.is_empty() {
            return Ok(HashMap::new());
        }
        (self.load)(keys).await
    }

    /// `foreign_key IN (parents whose label contains term)`.
    pub fn search(&self, foreign_key: &str, term: &str) -> Option<Condition> {
        self.label_known.then(|| {
            let parents = db::table(self.table.as_str())
                .select([self.key.as_str()])
                .filter(col(&self.label).contains(term));
            col(foreign_key).is_in(parents)
        })
    }

    /// The parent's label for the row's foreign key, as a scalar subquery to order by.
    pub fn label_of(&self, foreign_key: &str) -> Option<Builder> {
        self.label_known.then(|| {
            db::table(self.table.as_str())
                .select([self.label.as_str()])
                .filter(col(format!("{}.{}", self.table, self.key)).eq(col(foreign_key)))
        })
    }
}

impl fmt::Debug for ParentLoader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ParentLoader")
    }
}

async fn load_parents<P: Model + Serialize>(keys: Vec<Value>, label: String) -> laravel::Result<ParentLabels> {
    let key = P::META.key.name();
    let keys: Vec<Db<'static>> = keys.iter().map(to_db).collect();
    Ok(crate::tenancy::query::<P>()
        .filter(col(key).is_in(keys))
        .get()
        .await?
        .iter()
        .map(|parent| {
            let parent = record(parent);
            (
                parent.get(key).map(Value::to_string).unwrap_or_default(),
                parent.get(&label).cloned().unwrap_or(Value::Null),
            )
        })
        .collect())
}

/// A key or label read back from a query without a model: an integer or a string.
struct Scalar(Value);

impl Decode for Scalar {
    fn decode(row: &AnyRow, index: usize) -> laravel::Result<Self> {
        match i64::decode(row, index) {
            Ok(key) => Ok(Self(Value::from(key))),
            Err(_) => String::decode(row, index).map(|key| Self(Value::String(key))),
        }
    }
}

/// Counts the child rows of each parent, for a has-many count column.
#[derive(Clone)]
pub(crate) struct CountLoader {
    table: String,
    foreign_key: String,
    connection: Option<String>,
    /// False when the foreign key is not a column of the child, so the count cannot be loaded or sorted.
    known: bool,
}

impl CountLoader {
    pub fn new<C: Model>(foreign_key: impl Into<String>) -> Self {
        let foreign_key = foreign_key.into();
        Self {
            table: C::META.table.to_owned(),
            known: has_column::<C>(&foreign_key),
            connection: C::META.connection.map(str::to_owned),
            foreign_key,
        }
    }

    /// Counts the join rows of each parent, for a many-to-many count column.
    pub fn pivot(pivot: &Pivot) -> Self {
        Self {
            table: pivot.table.clone(),
            foreign_key: pivot.parent_column.clone(),
            connection: pivot.connection.clone(),
            known: true,
        }
    }

    /// Maps each parent key (as JSON text) to its child count with one grouped query. Parents without
    /// children are absent.
    pub async fn load(&self, keys: Vec<Value>) -> laravel::Result<HashMap<String, i64>> {
        if keys.is_empty() || !self.known {
            return Ok(HashMap::new());
        }
        let table = query_table(&self.table, self.connection.as_deref())?;
        let keys: Vec<Db<'static>> = keys.iter().map(to_db).collect();
        Ok(table
            .select((col(&self.foreign_key), col("*").count().alias("total")))
            .filter(col(&self.foreign_key).is_in(keys))
            .filter(crate::tenancy::table_condition(&self.table))
            .group_by([self.foreign_key.as_str()])
            .get::<(Scalar, i64)>()
            .await?
            .into_iter()
            .map(|(key, total)| (key.0.to_string(), total))
            .collect())
    }

    /// `parent_key IN (parents that have a child row)`.
    pub fn has_any(&self, parent_key: &str) -> Option<Condition> {
        self.known
            .then(|| col(parent_key).is_in(db::table(self.table.as_str()).select([self.foreign_key.as_str()])))
    }

    /// The child count of the row of `parent_table` as a scalar subquery to order by.
    pub fn count_of(&self, parent_table: &str, parent_key: &str) -> Option<Builder> {
        self.known.then(|| {
            db::table(self.table.as_str()).select([col("*").count()]).filter(
                col(format!("{}.{}", self.table, self.foreign_key)).eq(col(format!("{parent_table}.{parent_key}"))),
            )
        })
    }
}

impl fmt::Debug for CountLoader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CountLoader")
    }
}

/// A plain query on the table of a model, on the model's connection.
fn query_table(table: &str, connection: Option<&str>) -> laravel::Result<Builder> {
    Ok(match connection {
        Some(name) => db::connection(name)?.table(table),
        None => db::table(table),
    })
}

pub(crate) fn has_column<M: Model>(name: &str) -> bool {
    M::META.columns.iter().any(|column| column.name == name)
}

/// Converts a JSON scalar to a bindable database value.
pub(crate) fn to_db(value: &Value) -> Db<'static> {
    match value {
        Value::String(text) => Db::Text(Some(text.clone().into())),
        Value::Bool(flag) => Db::Boolean(Some(*flag)),
        Value::Number(number) if number.is_i64() => Db::BigInteger(number.as_i64()),
        Value::Number(number) => Db::Double(number.as_f64()),
        Value::Null => Db::Text(None),
        other => Db::json(other),
    }
}

/// A scalar as plain text: `"draft"` becomes `draft`, `3` becomes `3`.
pub(crate) fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub(crate) fn record(model: &impl Serialize) -> Map<String, Value> {
    match serde_json::to_value(model) {
        Ok(Value::Object(record)) => record,
        _ => Map::new(),
    }
}

pub(crate) fn pick<'a>(record: &Map<String, Value>, names: impl Iterator<Item = &'a str>) -> Map<String, Value> {
    names
        .map(|name| (name.to_owned(), record.get(name).cloned().unwrap_or(Value::Null)))
        .collect()
}
