//! Table views: tabs above the table that switch between sets of filters.
//!
//! Developers define preset views with [`Table::view`]; they narrow the query on the server and are chosen
//! with the `view` query parameter. Users save the table's current search, sort, filters, grouping, and
//! visible columns as named views of their own, which [`Panel::saved_views`](crate::Panel::saved_views)
//! stores per user and table in `admin_table_views`. A saved view is only a set of query parameters, so
//! switching to one is an ordinary table visit; the default view applies when the table is opened with no
//! parameters of its own.

use std::sync::Arc;

use laravel::db::Condition;
use laravel::http::Request;
use laravel::model::{create, model};
use laravel::prelude::Redirect;
use laravel::time::Timestamp;
use laravel::validation::InvalidInput;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{Input, Params, Table};
use crate::action::PanelUser;
use crate::form::choice::text;

const MAX_SAVED: u64 = 40;
const MAX_NAME: usize = 60;

#[derive(Clone, Default)]
pub(super) struct Views {
    presets: Vec<Preset>,
    saved: Option<Saved>,
    saved_off: bool,
}

impl std::fmt::Debug for Views {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Views").field("presets", &self.presets.len()).finish()
    }
}

#[derive(Clone)]
struct Preset {
    slug: String,
    label: String,
    scope: Arc<dyn Fn(ViewQuery) -> ViewQuery + Send + Sync>,
}

#[derive(Clone)]
struct Saved {
    key: String,
    user: Option<String>,
}

/// What a preset view narrows the table to.
#[derive(Default)]
pub struct ViewQuery {
    conditions: Vec<Condition>,
}

impl ViewQuery {
    /// Keeps the rows that match `condition`.
    #[must_use]
    pub fn filter(mut self, condition: Condition) -> Self {
        self.conditions.push(condition);
        self
    }
}

impl Table {
    /// Adds a tab that narrows the table with `scope`, on top of search and filters.
    ///
    /// ```ignore
    /// table.view("Published", |q| q.filter(col("status").eq("published")))
    /// ```
    ///
    /// The tab is chosen with `?view=published`, the label as a slug, which applies on the server, so the
    /// total, the pages, and "select all matching" follow it.
    #[must_use]
    pub fn view(
        mut self,
        label: impl Into<String>,
        scope: impl Fn(ViewQuery) -> ViewQuery + Send + Sync + 'static,
    ) -> Self {
        let label = label.into();
        self.views.presets.push(Preset {
            slug: slug(&label),
            label,
            scope: Arc::new(scope),
        });
        self
    }

    /// Turns the user's saved views off (`false`) for this table although the panel has
    /// [`saved_views`](crate::Panel::saved_views): no query loads them and the table offers none. A table with no
    /// search, sorting, filters, grouping or toggleable columns has nothing to save and offers none either.
    #[must_use]
    pub fn saved_views(mut self, enabled: bool) -> Self {
        self.views.saved_off = !enabled;
        self
    }

    fn offers_saved_views(&self) -> bool {
        !self.views.saved_off
            && (!self.filters.is_empty()
                || self.is_searchable()
                || self.has_grouping()
                || self.columns.iter().any(|column| column.sortable || column.toggleable))
    }

    fn attach_saved(mut self, key: String, user: Option<String>) -> Self {
        self.views.saved = Some(Saved { key, user });
        self
    }

    fn preset(&self, slug: Option<&str>) -> Option<&Preset> {
        let slug = slug?;
        self.views.presets.iter().find(|preset| preset.slug == slug)
    }

    /// The condition of the preset the request asked for, if it is one.
    pub(super) fn preset_condition(&self, slug: Option<&str>) -> Option<Condition> {
        let preset = self.preset(slug)?;
        let query = (preset.scope)(ViewQuery::default());
        (!query.conditions.is_empty()).then(|| laravel::db::all(query.conditions))
    }

    pub(super) fn has_views(&self) -> bool {
        !self.views.presets.is_empty() || self.views.saved.is_some()
    }

    pub(super) async fn load_saved(&self) -> laravel::Result<Vec<TableView>> {
        match &self.views.saved {
            Some(Saved { key, user: Some(user) }) => {
                TableView::query()
                    .filter(
                        TableView::user_id.eq(user)
                            & TableView::table_key.eq(key)
                            & TableView::panel.eq(crate::uploads::current_panel())
                            & tenant_condition(),
                    )
                    .order_by(TableView::name.asc())
                    .get()
                    .await
            }
            _ => Ok(Vec::new()),
        }
    }

    /// Uses the user's default view when the request names no search, sort, filter, group, or view.
    pub(super) fn apply_default(&self, input: &mut Input, params: &Params, saved: &[TableView]) -> Option<Vec<String>> {
        let table_params = [
            &params.search,
            &params.sort,
            &params.group,
            &params.view,
            &params.page,
            &params.cursor,
        ];
        let prefix = format!("{}[", params.filters);
        let named = input
            .0
            .keys()
            .any(|key| table_params.contains(&key) || key.starts_with(&prefix));
        if named {
            return None;
        }
        let default = saved.iter().find(|view| view.is_default)?;
        let state = &default.state;
        let mut set = |name: &str, value: Option<&Value>| {
            if let Some(value) = value.filter(|value| !text(value).is_empty()) {
                input.0.insert(name.to_owned(), text(value));
            }
        };
        set(&params.search, state.get("search"));
        set(&params.sort, state.get("sort"));
        set(&params.group, state.get("group"));
        if let Some(Value::Object(filters)) = state.get("filters") {
            for (name, value) in filters {
                set(&format!("{prefix}{name}]"), Some(value));
            }
        }
        match state.get("hidden") {
            Some(Value::Array(hidden)) => Some(hidden.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
            _ => None,
        }
    }

    pub(super) fn views_data(
        &self,
        params: &Params,
        active: Option<&str>,
        saved: Vec<TableView>,
        hidden: Option<Vec<String>>,
    ) -> Option<ViewsData> {
        self.has_views().then(|| ViewsData {
            param: params.view.clone(),
            hidden,
            presets: self
                .views
                .presets
                .iter()
                .map(|preset| PresetData {
                    slug: preset.slug.clone(),
                    label: preset.label.clone(),
                })
                .collect(),
            active: self.preset(active).map(|preset| preset.slug.clone()),
            savable: self.views.saved.as_ref().is_some_and(|saved| saved.user.is_some()),
            saved: saved
                .into_iter()
                .map(|view| SavedViewData {
                    id: view.id,
                    name: view.name,
                    state: view.state,
                    default: view.is_default,
                })
                .collect(),
        })
    }
}

fn slug(label: &str) -> String {
    let mut slug = String::new();
    for word in label
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if !slug.is_empty() {
            slug.push('-');
        }
        slug.push_str(&word.to_lowercase());
    }
    slug
}

/// The tabs of a table.
#[derive(Debug, Serialize)]
pub struct ViewsData {
    pub param: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<Vec<String>>,
    pub presets: Vec<PresetData>,
    pub active: Option<String>,
    pub saved: Vec<SavedViewData>,
    pub savable: bool,
}

#[derive(Debug, Serialize)]
pub struct PresetData {
    pub slug: String,
    pub label: String,
}

#[derive(Debug, Serialize)]
pub struct SavedViewData {
    pub id: i64,
    pub name: String,
    pub state: Value,
    pub default: bool,
}

#[model(table = "admin_table_views")]
pub(crate) struct TableView {
    pub id: i64,
    pub user_id: String,
    pub table_key: String,
    pub panel: String,
    pub tenant: Option<String>,
    pub name: String,
    pub state: Value,
    #[default]
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

fn tenant_condition() -> Condition {
    match crate::tenancy::active_key() {
        Some(tenant) => TableView::tenant.eq(tenant),
        None => TableView::tenant.is_null(),
    }
}

/// Resolves who the request is for and makes the table's saved views theirs.
pub(crate) async fn attach(table: Table, key: String, request: &Arc<Request>) -> laravel::Result<Table> {
    if !table.offers_saved_views() {
        return Ok(table);
    }
    let user = match request.extension::<PanelUser>() {
        Some(loader) => (loader.0)(Arc::clone(request)).await?.and_then(|user| user.id),
        None => None,
    };
    Ok(table.attach_saved(key, user))
}

/// Runs `save`, `default`, or `delete` for the signed-in user's views of the table.
pub(super) async fn run(table: &Table, operation: &str, request: &Arc<Request>) -> laravel::Result<Redirect> {
    let Some(Saved { key, user: Some(user) }) = &table.views.saved else {
        return Err(laravel::abort(403));
    };
    let input: Map<String, Value> = request.parse()?;
    let panel = crate::uploads::current_panel();
    let mine = || {
        TableView::query().filter(
            TableView::user_id.eq(user)
                & TableView::table_key.eq(key)
                & TableView::panel.eq(&panel)
                & tenant_condition(),
        )
    };
    match operation {
        "save" => {
            let name = input.get("name").map(text).unwrap_or_default().trim().to_owned();
            if name.is_empty() || name.chars().count() > MAX_NAME {
                return Err(InvalidInput::new()
                    .with(
                        "name",
                        crate::i18n::lang::trans_with("views.name_too_long", [("max", MAX_NAME)]),
                    )
                    .into());
            }
            let state = clean_state(table, input.get("state"));
            let existing = mine().filter(TableView::name.eq(&name)).first().await?;
            let id = match existing {
                Some(view) => {
                    mine().filter(TableView::id.eq(view.id)).update().state(state).await?;
                    view.id
                }
                None => {
                    if mine().count().await? >= MAX_SAVED {
                        return Err(InvalidInput::new()
                            .with("name", crate::i18n::lang::trans("views.limit_reached"))
                            .into());
                    }
                    create!(TableView {
                        user_id: user.clone(),
                        table_key: key.clone(),
                        panel: panel.clone(),
                        tenant: crate::tenancy::active_key(),
                        name,
                        state
                    })
                    .await?
                    .id
                }
            };
            if input.get("default").and_then(Value::as_bool) == Some(true) {
                make_default(mine(), Some(id)).await?;
            }
        }
        "default" => {
            let id = input.get("id").and_then(Value::as_i64);
            make_default(mine(), id).await?;
        }
        "delete" => {
            let id = input
                .get("id")
                .and_then(Value::as_i64)
                .ok_or_else(|| laravel::abort(422))?;
            mine().filter(TableView::id.eq(id)).delete().await?;
        }
        _ => return Err(laravel::abort(404)),
    }
    Ok(Redirect::back())
}

async fn make_default(mine: laravel::db::Builder<TableView>, id: Option<i64>) -> laravel::Result<()> {
    mine.clone().update().is_default(false).await?;
    if let Some(id) = id {
        mine.filter(TableView::id.eq(id)).update().is_default(true).await?;
    }
    Ok(())
}

/// The parts of the saved state the table understands: text for search, sort and group, the table's own
/// filters by name, and the names of its columns.
fn clean_state(table: &Table, state: Option<&Value>) -> Value {
    let state = state.and_then(Value::as_object).cloned().unwrap_or_default();
    let text_of = |name: &str| {
        state
            .get(name)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty() && value.len() <= 2000)
            .map(str::to_owned)
    };
    let filters: Map<String, Value> = match state.get("filters") {
        Some(Value::Object(filters)) => filters
            .iter()
            .filter(|(name, value)| {
                table.filters.iter().any(|filter| &filter.name == *name)
                    && value.as_str().is_some_and(|value| value.len() <= 4000)
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect(),
        _ => Map::new(),
    };
    let hidden: Vec<&str> = match state.get("hidden") {
        Some(Value::Array(hidden)) => hidden
            .iter()
            .filter_map(Value::as_str)
            .filter(|name| table.columns.iter().any(|column| column.name == *name))
            .collect(),
        _ => Vec::new(),
    };
    json!({
        "search": text_of("search"),
        "sort": text_of("sort"),
        "group": text_of("group"),
        "filters": filters,
        "hidden": hidden,
    })
}
