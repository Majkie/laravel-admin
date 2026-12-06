//! Table schemas: [`Table`], [`Column`], [`Filter`], and their builders.
//!
//! A table works on its own in any handler: [`Table::load`] applies search, sort, filters, and
//! pagination from the request's query string and returns serializable [`TableData`].

use std::any::TypeId;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::future::Future;
use std::sync::Arc;

use laravel::db::{self, Condition, Direction, Order, col, expr};
use laravel::http::{Json, Request};
use laravel::model::Model;
use laravel::pagination::Paginator;
use laravel::prelude::Redirect;
use laravel::task;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::action::{Action, ActionData, Builtin, Placement, RecordLabels, RowAction};
use crate::form::choice::{
    ChoiceLoader, OPTION_LIMIT, OptionsPage, has_column, pick, record, search_term, text, to_db,
};
use crate::table::filters::ResolvedFilter;
use crate::table::inline::{CellMeta, row_meta};
use crate::table::search::{CustomSearch, FullTextSearch, TableSearch};

mod columns;
pub(crate) mod cursor;
mod data;
mod export;
pub(crate) mod filters;
mod grouping;
pub(crate) mod inline;
mod record_actions;
mod reorder;
pub(crate) mod search;
mod search_condition;
mod summaries;
mod trashed;
mod views;

pub use columns::*;
pub use data::*;
pub use filters::{DatePreset, DateRangeFilter, Filter, QueryBuilder, SelectFilter};
pub use grouping::{GroupData, GroupOption, GroupingData};
pub use reorder::ReorderData;
pub use summaries::{Summarize, SummaryData};
pub use trashed::TrashedFilter;
pub(crate) use trashed::soft_deletes;
pub(crate) use views::attach as attach_saved_views;
pub use views::{PresetData, SavedViewData, ViewQuery, ViewsData};

const DEFAULT_PER_PAGE: u64 = 15;

/// How many rows check their actions' authorization at once.
const ROW_CONCURRENCY: usize = 4;

/// How many independent loads of one table (filters, relationship columns) run at once.
const CONCURRENCY: usize = 4;

#[derive(Clone)]
struct RecordUrl(Arc<dyn Fn(&str) -> String + Send + Sync>);

impl fmt::Debug for RecordUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecordUrl")
    }
}

/// A table schema. [`load`](Self::load) turns it into rows for the current request.
#[derive(Debug, Clone, Default)]
pub struct Table {
    pub columns: Vec<Column>,
    pub filters: Vec<Filter>,
    name: Option<String>,
    default_sort: Option<(String, Direction)>,
    per_page: Option<u64>,
    cursor_pagination: bool,
    search: TableSearch,
    record_url: Option<RecordUrl>,
    scopes: Vec<Scope>,
    actions: Option<Vec<Action>>,
    bulk_actions: Option<Vec<Action>>,
    header_actions: Vec<Action>,
    actions_url: Option<String>,
    filter_options_url: Option<String>,
    record_labels: Option<RecordLabels>,
    grouping: grouping::Grouping,
    reorder: Option<reorder::Reorder>,
    views: views::Views,
}

/// `column = value`, or a condition that matches nothing when the model has no such column.
pub(crate) fn equals_condition<M: Model>(column: &str, value: &Value) -> Condition {
    if has_column::<M>(column) {
        col(column).eq(to_db(value))
    } else {
        db::raw!("1 = 0").into()
    }
}

/// A constraint applied to every load of a table, whatever the request asks for.
#[derive(Debug, Clone)]
enum Scope {
    Condition(Condition),
    Equals(String, Value),
}

impl Table {
    #[must_use]
    pub fn make() -> Self {
        Self::default()
    }

    /// Sets the columns, replacing any added before.
    #[must_use]
    pub fn columns<C: Into<Column>>(mut self, columns: impl IntoIterator<Item = C>) -> Self {
        self.columns = columns.into_iter().map(Into::into).collect();
        self
    }

    /// Appends one column; use this to mix column builders of different types.
    #[must_use]
    pub fn column(mut self, column: impl Into<Column>) -> Self {
        self.columns.push(column.into());
        self
    }

    /// Sets the filters, replacing any added before.
    #[must_use]
    pub fn filters<F: Into<Filter>>(mut self, filters: impl IntoIterator<Item = F>) -> Self {
        self.filters = filters.into_iter().map(Into::into).collect();
        self
    }

    /// Appends one filter.
    #[must_use]
    pub fn filter(mut self, filter: impl Into<Filter>) -> Self {
        self.filters.push(filter.into());
        self
    }

    /// Prefixes the query parameters (`posts_search`, `posts_sort`, ..) so several tables can share a page.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The order used when the request has no valid `sort`.
    #[must_use]
    pub fn default_sort(mut self, column: impl Into<String>, direction: Direction) -> Self {
        self.default_sort = Some((column.into(), direction));
        self
    }

    #[must_use]
    pub fn per_page(mut self, per_page: u64) -> Self {
        self.per_page = Some(per_page);
        self
    }

    /// Pages by cursor instead of by page number: Previous and Next only, no totals, and no `COUNT` query.
    ///
    /// Each page starts after the last row of the one before it (`WHERE sort > ? OR (sort = ? AND id > ?)`),
    /// so it costs the same on page 1 and page 10,000, and rows added meanwhile never shift between pages.
    /// Offset pagination with page numbers stays the default. The cursor travels in the `cursor` query
    /// parameter (`posts_cursor` for a table named `posts`); changing the search, sort, or a filter drops
    /// it, and a cursor that is not valid for the table reads as the first page.
    ///
    /// Every sortable column works, including relationship labels and counts, and NULL values sort last in
    /// both directions. Sorting by a subquery cannot use an index, in cursor mode as in offset mode.
    /// Pages are ordered by the sort and then the key, so a unique or indexed sort column keeps deep pages fast.
    #[must_use]
    pub fn cursor_paginate(mut self) -> Self {
        assert!(
            !self.has_grouping(),
            "a table cannot be grouped and cursor-paginated: cursor pages have no stable groups"
        );
        self.cursor_pagination = true;
        self
    }

    /// Searches with the database's full-text index instead of `LIKE '%term%'`; see [`FullTextSearch`].
    ///
    /// The index replaces `LIKE` on the table's own [`searchable`](Column::searchable) columns. Searchable
    /// relationship columns still search their parent's label with `LIKE`, and a row matches when either
    /// finds it.
    #[must_use]
    pub fn full_text_search(mut self, search: FullTextSearch) -> Self {
        self.search = TableSearch::FullText(search);
        self
    }

    /// Searches with a condition of your own, built from the search term, such as a row filter on an `IN`
    /// list of ids a search service found. Like [`full_text_search`](Self::full_text_search), it replaces
    /// `LIKE` on the table's own columns and combines with searchable relationship columns by `OR`.
    ///
    /// For a condition that takes async work, use [`search_using_async`](Self::search_using_async).
    #[must_use]
    pub fn search_using(mut self, search: impl Fn(&str) -> Condition + Send + Sync + 'static) -> Self {
        self.search = TableSearch::Custom(CustomSearch::new(move |term: String| {
            let condition = search(&term);
            async move { Ok(condition) }
        }));
        self
    }

    /// [`search_using`](Self::search_using) for a search that awaits, such as a call to a search service:
    ///
    /// ```ignore
    /// table.search_using_async(|term| async move {
    ///     let ids = Post::search(term).keys().await?;
    ///     Ok(col("id").is_in(ids))
    /// })
    /// ```
    #[must_use]
    pub fn search_using_async<F, Fut>(mut self, search: F) -> Self
    where
        F: Fn(String) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Condition>> + Send + 'static,
    {
        self.search = TableSearch::Custom(CustomSearch::new(search));
        self
    }

    /// Links each row to the URL built from its key.
    #[must_use]
    pub fn record_url(mut self, url: impl Fn(&str) -> String + Send + Sync + 'static) -> Self {
        self.record_url = Some(RecordUrl(Arc::new(url)));
        self
    }

    /// Constrains the table to rows matching `condition`, on top of search, filters, and sorting.
    #[must_use]
    pub fn scope(mut self, condition: Condition) -> Self {
        self.scopes.push(Scope::Condition(condition));
        self
    }

    /// Constrains the table to rows where `column` equals `value`, such as `where_eq("author_id", 3)`.
    ///
    /// The column must belong to the model; an unknown column matches no rows rather than all of them.
    #[must_use]
    pub fn where_eq(mut self, column: impl Into<String>, value: impl Into<Value>) -> Self {
        self.scopes.push(Scope::Equals(column.into(), value.into()));
        self
    }

    /// Sets the row actions, shown on each row. An empty list shows none, even where a resource would add defaults.
    #[must_use]
    pub fn actions<A: Into<Action>>(mut self, actions: impl IntoIterator<Item = A>) -> Self {
        self.actions = Some(actions.into_iter().map(Into::into).collect());
        self
    }

    #[must_use]
    pub fn action(mut self, action: impl Into<Action>) -> Self {
        self.actions.get_or_insert_with(Vec::new).push(action.into());
        self
    }

    #[must_use]
    pub fn bulk_action(mut self, action: impl Into<Action>) -> Self {
        self.bulk_actions.get_or_insert_with(Vec::new).push(action.into());
        self
    }

    #[must_use]
    pub fn header_action(mut self, action: impl Into<Action>) -> Self {
        self.header_actions.push(action.into());
        self
    }

    /// Sets the bulk actions, which run on the rows selected with the checkboxes.
    #[must_use]
    pub fn bulk_actions<A: Into<Action>>(mut self, actions: impl IntoIterator<Item = A>) -> Self {
        self.bulk_actions = Some(actions.into_iter().map(Into::into).collect());
        self
    }

    /// Sets the header actions, shown above the table and not tied to a record.
    #[must_use]
    pub fn header_actions<A: Into<Action>>(mut self, actions: impl IntoIterator<Item = A>) -> Self {
        self.header_actions = actions.into_iter().map(Into::into).collect();
        self
    }

    /// The URL actions are posted to as `{url}/{name}`, with `{ keys, data }` as the body.
    ///
    /// Route it to a handler that calls [`run_action`](Self::run_action). Relationship selects in an action's
    /// dialog search as the user types at `{url}/{name}/options/{field}`; route that to a handler that calls
    /// [`action_options`](Self::action_options), or the selects load every option up front.
    #[must_use]
    pub fn actions_url(mut self, url: impl Into<String>) -> Self {
        self.actions_url = Some(url.into());
        self
    }

    /// What the table calls its records, such as `("post", "posts")`, for default dialogs and toasts.
    #[must_use]
    pub fn record_labels(mut self, singular: impl Into<String>, plural: impl Into<String>) -> Self {
        self.record_labels = Some(RecordLabels {
            singular: singular.into(),
            plural: plural.into(),
        });
        self
    }

    /// Runs the action named `name` on the `keys` of the request body, `{ "keys": [..], "data": {..} }`.
    ///
    /// Answers with a redirect back and a `toast` flash. A bulk action skips the selected records it is
    /// not visible (see [`Action::visible`]) or not authorized (see [`Action::authorize`]) for, and
    /// those whose key no longer exists, and the toast says how many: "Posts published. 2 of 5 skipped."
    /// When nothing is left to run on the answer is a 403 (or a 404 when no key exists), and so it is for a
    /// row action on a record it is not allowed for. A malformed key is a 404, and invalid form `data` a
    /// validation failure on the form's fields. Bulk actions load their records with one query.
    /// Only the table's own rows can be targeted: its scopes apply.
    ///
    /// Instead of `keys`, a bulk action may run on every row that matches the table's search and filters,
    /// as the "Select all N matching" button of a paginated table sends it:
    /// `{ "matching": { "search": "foo", "filters": { "status": "draft" } } }`. The rows are read in
    /// batches of 200 by key and the handler runs once per batch (so a [`handle_all`](Action::handle_all)
    /// handler sees at most 200 records at a time), each batch authorized like selected keys.
    ///
    /// The name `column:{name}` saves an edit of an editable column of the table, such as a
    /// [`ToggleColumn`], with `{ "key": .., "value": .. }` as the body. It is the same endpoint, so it works
    /// wherever the table's actions do.
    pub async fn run_action<M: Model + Serialize>(
        &self,
        name: &str,
        request: &Arc<Request>,
    ) -> laravel::Result<Redirect> {
        match name.strip_prefix("column:") {
            Some(column) => crate::table::inline::update::<M>(self, column, request).await,
            None => match name.strip_prefix("views:") {
                Some(operation) => views::run(self, operation, request).await,
                None if name == "reorder" => reorder::run::<M>(self, request).await,
                None => crate::action::run::<M>(self, name, request).await,
            },
        }
    }

    /// The URL searchable relationship filters fetch their options from, as `{url}/{filter}`.
    ///
    /// Route it to a handler that calls [`filter_options`](Self::filter_options). Without it, relationship
    /// filters load every option up front, as if they were preloaded.
    #[must_use]
    pub fn filter_options_url(mut self, url: impl Into<String>) -> Self {
        self.filter_options_url = Some(url.into());
        self
    }

    /// Answers a search of the options of the relationship filter `name` for `?search=..`, up to 25 rows.
    ///
    /// A name that is not a relationship filter is a 404.
    pub async fn filter_options(&self, name: &str, request: &Request) -> laravel::Result<Json<OptionsPage>> {
        let source = self
            .filters
            .iter()
            .find(|filter| filter.name == name)
            .and_then(|filter| filter.source.as_ref())
            .ok_or_else(|| laravel::abort(404))?;
        Ok(Json(source.loader.search(&search_term(request), OPTION_LIMIT).await?))
    }

    /// Answers a search of the options of the relationship `field` in the form of the action `name`, for
    /// `?search=..`, up to 25 rows.
    ///
    /// Forms in an action's dialog search here as the user types when the table has an
    /// [`actions_url`](Self::actions_url): route `{actions_url}/{name}/options/{field}` to a handler that calls
    /// this. An unknown action, an action without a form, or a field that is not a relationship is a 404, and
    /// an action the request may not use a 403.
    pub async fn action_options(
        &self,
        name: &str,
        field: &str,
        request: &Arc<Request>,
    ) -> laravel::Result<Json<OptionsPage>> {
        let action = self
            .actions
            .iter()
            .chain(&self.bulk_actions)
            .flatten()
            .chain(&self.header_actions)
            .find(|action| action.name() == name && action.form_ref().is_some())
            .ok_or_else(|| laravel::abort(404))?;
        if !action.permitted(request).await? {
            return Err(laravel::abort(403));
        }
        match action.form_ref() {
            Some(form) => form.options(field, request).await,
            None => Err(laravel::abort(404)),
        }
    }

    /// Answers a live request of the form in the dialog of the action `name`: the closures of its fields run
    /// and the answer says what to change. See [`Form::state_update`](crate::Form::state_update).
    ///
    /// The dialog posts to `{actions_url}/{name}/form-state` when the table has an
    /// [`actions_url`](Self::actions_url); route that to a handler that calls this. An unknown action or one
    /// without a form is a 404, and an action the request may not use a 403.
    pub async fn action_form_state(
        &self,
        name: &str,
        request: Arc<Request>,
    ) -> laravel::Result<Json<crate::form::LiveResponse>> {
        let action = self
            .actions
            .iter()
            .chain(&self.bulk_actions)
            .flatten()
            .chain(&self.header_actions)
            .find(|action| action.name() == name && action.form_ref().is_some())
            .ok_or_else(|| laravel::abort(404))?;
        if !action.permitted(&request).await? {
            return Err(laravel::abort(403));
        }
        match action.form_ref() {
            Some(form) => {
                let searching = self.actions_url.as_ref().map(|url| format!("{url}/{name}/options"));
                match searching {
                    Some(url) => form.clone().options_url(url).state_update(request).await,
                    None => form.state_update(request).await,
                }
            }
            None => Err(laravel::abort(404)),
        }
    }

    /// Sets the default actions of a resource, for the lists the table has not set itself.
    pub(crate) fn default_actions(
        mut self,
        actions: impl IntoIterator<Item = Action>,
        bulk_actions: impl IntoIterator<Item = Action>,
    ) -> Self {
        self.actions.get_or_insert_with(|| actions.into_iter().collect());
        self.bulk_actions
            .get_or_insert_with(|| bulk_actions.into_iter().collect());
        self
    }

    /// Adds actions after the row and bulk actions the table has, such as a relation's detach.
    pub(crate) fn append_actions(
        mut self,
        actions: impl IntoIterator<Item = Action>,
        bulk_actions: impl IntoIterator<Item = Action>,
    ) -> Self {
        self.actions.get_or_insert_with(Vec::new).extend(actions);
        self.bulk_actions.get_or_insert_with(Vec::new).extend(bulk_actions);
        self
    }

    pub(crate) fn retain_actions(mut self, keep: impl Fn(&Action) -> bool) -> Self {
        for list in [&mut self.actions, &mut self.bulk_actions].into_iter().flatten() {
            list.retain(&keep);
        }
        self.header_actions.retain(&keep);
        self
    }

    /// Replaces each action of the row and bulk lists with `change(action)`.
    pub(crate) fn map_actions(mut self, change: impl Fn(Action) -> Action) -> Self {
        for list in [&mut self.actions, &mut self.bulk_actions].into_iter().flatten() {
            *list = std::mem::take(list).into_iter().map(&change).collect();
        }
        self.header_actions = std::mem::take(&mut self.header_actions)
            .into_iter()
            .map(&change)
            .collect();
        self
    }

    pub(crate) fn import_action(&self) -> Option<Arc<crate::action::import::Import>> {
        self.header_actions.iter().find_map(|action| action.imported().cloned())
    }

    pub(crate) fn has_import(&self) -> bool {
        self.header_actions.iter().any(|action| action.imported().is_some())
    }

    pub(crate) fn has_action(&self, name: &str) -> bool {
        self.placed_actions().iter().any(|(_, action)| action.name() == name)
    }

    /// Replaces each column with `change(column)`.
    pub(crate) fn map_columns(mut self, change: impl Fn(Column) -> Column) -> Self {
        self.columns = std::mem::take(&mut self.columns).into_iter().map(change).collect();
        self
    }

    pub(crate) fn default_record_labels(mut self, singular: String, plural: String) -> Self {
        self.record_labels.get_or_insert(RecordLabels { singular, plural });
        self
    }

    pub(crate) fn index_url(&self) -> Option<String> {
        self.actions_url
            .as_deref()
            .map(|url| url.trim_end_matches('/').trim_end_matches("/actions").to_owned())
    }

    pub(crate) fn labels(&self) -> RecordLabels {
        self.record_labels.clone().unwrap_or_default()
    }

    pub(crate) fn is_cursor_paginated(&self) -> bool {
        self.cursor_pagination
    }

    pub(crate) fn sort_default(&self) -> Option<(&str, Direction)> {
        self.default_sort
            .as_ref()
            .map(|(column, direction)| (column.as_str(), *direction))
    }

    pub(crate) fn is_searchable(&self) -> bool {
        !matches!(self.search, TableSearch::Columns) || self.columns.iter().any(|column| column.searchable)
    }

    pub(crate) fn page_size(&self) -> u64 {
        self.per_page.unwrap_or(DEFAULT_PER_PAGE)
    }

    pub(crate) fn placed_actions(&self) -> Vec<(Placement, &Action)> {
        fn placed(placement: Placement, actions: Option<&[Action]>) -> impl Iterator<Item = (Placement, &Action)> {
            actions
                .unwrap_or_default()
                .iter()
                .map(move |action| (placement, action))
        }
        placed(Placement::Row, self.actions.as_deref())
            .chain(placed(Placement::Bulk, self.bulk_actions.as_deref()))
            .chain(placed(Placement::Header, Some(&self.header_actions)))
            .collect()
    }

    /// The action for a request that targets `keys` records: a header action for none, a row action
    /// for one, and a bulk action for one or more.
    pub(crate) fn find_action(&self, name: &str, keys: usize) -> Option<&Action> {
        fn find<'a>(actions: &'a [Action], name: &str) -> Option<&'a Action> {
            actions.iter().find(|action| action.name() == name)
        }
        let rows = self.actions.as_deref().unwrap_or_default();
        let bulk = self.bulk_actions.as_deref().unwrap_or_default();
        match keys {
            0 => find(&self.header_actions, name),
            1 => find(rows, name).or_else(|| find(bulk, name)),
            _ => find(bulk, name),
        }
    }

    pub(crate) fn scoped_query<M: Model>(&self) -> db::Builder<M> {
        let query = self.base_query::<M>();
        if trashed::soft_deletes::<M>() {
            query.filter(col(qualified::<M>(trashed::COLUMN)).is_null())
        } else {
            query
        }
    }

    /// The model's query with the table's scopes applied, including the soft-deleted rows.
    pub(crate) fn base_query<M: Model>(&self) -> db::Builder<M> {
        self.scopes.iter().fold(crate::tenancy::query::<M>(), |query, scope| {
            query.filter(match scope {
                Scope::Condition(condition) => condition.clone(),
                Scope::Equals(column, value) => equals_condition::<M>(column, value),
            })
        })
    }

    pub(crate) fn per_page_or(mut self, per_page: u64) -> Self {
        self.per_page.get_or_insert(per_page);
        self
    }

    fn params(&self) -> Params {
        let param = |param: &str| match &self.name {
            Some(name) => format!("{name}_{param}"),
            None => param.to_owned(),
        };
        Params {
            search: param("search"),
            sort: param("sort"),
            filters: param("filters"),
            page: param("page"),
            cursor: param("cursor"),
            group: if self.has_grouping() {
                param("group")
            } else {
                String::new()
            },
            view: if self.has_views() { param("view") } else { String::new() },
        }
    }

    /// Loads the page of `M` rows for the request.
    ///
    /// Reads `?search=foo&sort=-title&filters[status]=draft&page=2`. Unknown or non-sortable sorts,
    /// unknown filters, and filter values outside the filter's options are ignored. Without a
    /// valid sort or a default sort, rows are newest key first.
    pub async fn load<M: Model + Serialize>(&self, request: &Request) -> laravel::Result<TableData> {
        for action in self.actions.iter().chain(&self.bulk_actions).flatten() {
            assert!(
                action.bound_to::<M>(),
                "the action `{}` takes a different model than the table loads",
                action.name()
            );
        }
        let (row_actions, bulk_actions, header_actions, saved_views) = task::try_join!(
            permitted(self.actions.as_deref(), request),
            permitted(self.bulk_actions.as_deref(), request),
            permitted(Some(&self.header_actions), request),
            self.load_saved(),
        )?;
        let params = self.params();
        let mut input = Input::parse(request);
        let default_hidden = self.apply_default(&mut input, &params, &saved_views);
        let query = self.base_query::<M>();

        let search = input.get(&params.search).map(str::trim).filter(|term| !term.is_empty());
        let (query, resolved_filters) = self
            .narrow(query, search, |name| {
                input.get(&format!("{}[{name}]", params.filters)).map(str::to_owned)
            })
            .await?;
        let mut query = self.with_trash_scope::<M>(query, &resolved_filters);
        let active_view = input.get(&params.view);
        if let Some(condition) = self.preset_condition(active_view) {
            query = query.filter(condition);
        }
        let filters = self
            .filters
            .iter()
            .zip(resolved_filters)
            .map(|(filter, resolved)| FilterData {
                kind: filter.kind.name(),
                config: filter.config(),
                name: filter.name.clone(),
                label: filter.label.clone(),
                value: resolved.applied.as_ref().map(text),
                searchable: resolved.options_url.is_some(),
                options_url: resolved.options_url,
                options: resolved.options,
            })
            .collect::<Vec<_>>();

        let sort = self.applied_sort::<M>(input.get(&params.sort));
        let group = self.active_group::<M>(input.get(&params.group));
        let aggregate_base = query.clone();
        let per_page = self.per_page.unwrap_or(DEFAULT_PER_PAGE);
        let record_labels = self.labels();
        let soft = trashed::soft_deletes::<M>();
        let actions_url = self.actions_url.as_deref();
        let fetch = async {
            if self.cursor_pagination {
                let by = sort.as_ref().and_then(|sort| {
                    let by = self.sort_by::<M>(&sort.column)?;
                    Some(cursor::Sort {
                        expr: by.expr,
                        direction: sort.direction,
                        nullable: by.nullable,
                    })
                });
                Ok(Fetched::Cursor(
                    cursor::fetch(query, by.as_ref(), per_page, input.get(&params.cursor)).await?,
                ))
            } else {
                if let Some(group) = &group {
                    query = self.order_by_group::<M>(query, group);
                }
                query = match &sort {
                    Some(sort) => query
                        .order_by(
                            self.order::<M>(&sort.column, sort.direction)
                                .unwrap_or_else(|| M::META.key.desc()),
                        )
                        .order_by(M::META.key.asc()),
                    None => query.order_by(M::META.key.desc()),
                };
                Ok(Fetched::Offset(
                    query
                        .paginate(per_page)
                        .page_name(params.page.clone())
                        .page(input.get(&params.page).and_then(|page| page.parse::<u64>().ok()))
                        .await?
                        .with_query_string(),
                ))
            }
        };
        let (fetched, (actions, bulk_actions_data, header_actions_data)) = task::try_join!(fetch, async {
            task::try_join!(
                describe(
                    &row_actions,
                    Placement::Row,
                    &record_labels,
                    actions_url,
                    &self.columns,
                    soft
                ),
                describe(
                    &bulk_actions,
                    Placement::Bulk,
                    &record_labels,
                    actions_url,
                    &self.columns,
                    soft
                ),
                describe(
                    &header_actions,
                    Placement::Header,
                    &record_labels,
                    actions_url,
                    &self.columns,
                    soft
                ),
            )
        })?;

        let key = M::META.key.name();
        let table_url = self.record_url.as_ref().map(|url| move |key: &str| (url.0)(key));
        let models = match &fetched {
            Fetched::Offset(page) => page.items(),
            Fetched::Cursor(page) => &page.items,
        };
        let checked = task::map(models, ROW_CONCURRENCY, |model| {
            let (row_actions, bulk_actions) = (&row_actions, &bulk_actions);
            async move {
                let both: Vec<&Action> = row_actions.iter().chain(bulk_actions).copied().collect();
                task::map(both, CONCURRENCY, |action| async move {
                    Ok::<_, laravel::Error>(action.is_visible_for(model) && action.permitted_for(request, model).await?)
                })
                .await
            }
        })
        .await?;
        let mut metas = if self
            .columns
            .iter()
            .any(|column| column.inline.is_some() || !column.hooks.is_empty())
        {
            assert!(
                self.columns.iter().all(|column| column.hooks.bound_to::<M>()),
                "a column takes a different model than the table loads"
            );
            task::map(models, ROW_CONCURRENCY, |model| row_meta(&self.columns, request, model)).await?
        } else {
            Vec::new()
        }
        .into_iter();
        let mut prepared = Vec::new();
        for (model, allowed) in models.iter().zip(checked) {
            let record = record(model);
            let row_key = text(record.get(key).unwrap_or(&Value::Null));
            let (row_allowed, bulk_allowed) = allowed.split_at(row_actions.len());
            let mut actions = Vec::new();
            let mut editable = true;
            for (action, &allowed) in row_actions.iter().zip(row_allowed) {
                if action.builtin() == Some(Builtin::Edit) {
                    editable = allowed;
                }
                if !allowed {
                    continue;
                }
                let url = action.link_for(&row_key, table_url.as_ref().map(|url| url as &dyn Fn(&str) -> String));
                if action.is_link() && url.is_none() {
                    continue;
                }
                actions.push(RowAction {
                    name: action.name().to_owned(),
                    url,
                    values: action.dialog_values(&record, model),
                });
            }
            let bulk = bulk_actions
                .iter()
                .zip(bulk_allowed)
                .filter(|(_, allowed)| **allowed)
                .map(|(action, _)| action.name().to_owned())
                .collect();
            prepared.push(Loaded {
                record,
                actions,
                bulk_actions: bulk,
                editable,
                meta: metas.next().unwrap_or_default(),
            });
        }

        let page_keys: Vec<Value> = prepared
            .iter()
            .filter_map(|loaded| loaded.record.get(key).cloned())
            .collect();
        let group_scope = group
            .as_deref()
            .map(|column| Self::group_scope(column, prepared.iter().map(|loaded| &loaded.record)));
        let (labels, counts, related, mut aggregates) = task::try_join!(
            self.relationship_labels(&prepared),
            self.child_counts(&prepared, key),
            self.related_labels(&prepared, key),
            self.aggregate::<M>(aggregate_base, &page_keys, group_scope.as_ref()),
        )?;
        let mut rows = prepared
            .into_iter()
            .map(
                |Loaded {
                     record,
                     actions,
                     bulk_actions,
                     editable,
                     meta,
                 }| Row {
                    key: text(record.get(key).unwrap_or(&Value::Null)),
                    url: self
                        .record_url
                        .as_ref()
                        .filter(|_| editable)
                        .map(|url| (url.0)(&text(record.get(key).unwrap_or(&Value::Null)))),
                    values: self.values(&record, &labels, &counts, &related, key),
                    group: group
                        .as_ref()
                        .map(|group| grouping::key(record.get(group).unwrap_or(&Value::Null))),
                    actions,
                    bulk_actions,
                    meta,
                    trashed: record
                        .get(trashed::COLUMN)
                        .is_some_and(|deleted_at| !deleted_at.is_null()),
                },
            )
            .collect::<Vec<_>>();
        self.resolve_images(&mut rows).await;
        let summaries = aggregates.summary.take();
        let grouping = self.grouping_data::<M>(&params.group, group.as_deref(), &rows, aggregates);
        let reorder = self.reorder_data::<M>(sort.as_ref(), group.is_some(), self.actions_url.as_deref());
        let views = self.views_data(&params, active_view, saved_views, default_hidden);
        let mut rows = rows.into_iter();
        let rows = match fetched {
            Fetched::Offset(page) => {
                Rows::Offset(page.map(|_| rows.next().expect("every model of the page has a row")))
            }
            Fetched::Cursor(page) => Rows::Cursor(CursorRows {
                mode: "cursor",
                data: rows.collect(),
                per_page,
                next_url: page
                    .next
                    .as_deref()
                    .map(|cursor| cursor_url(request, &params.cursor, cursor)),
                prev_url: page
                    .previous
                    .as_deref()
                    .map(|cursor| cursor_url(request, &params.cursor, cursor)),
                next_cursor: page.next,
                prev_cursor: page.previous,
            }),
        };

        Ok(TableData {
            columns: self.columns.clone(),
            filters,
            searchable: !matches!(self.search, TableSearch::Columns)
                || self.columns.iter().any(|column| column.searchable),
            search: search.map(str::to_owned),
            sort: sort.map(|sort| SortData {
                column: sort.column,
                direction: if sort.direction == Direction::Asc {
                    "asc"
                } else {
                    "desc"
                },
            }),
            params,
            rows,
            actions,
            bulk_actions: bulk_actions_data,
            header_actions: header_actions_data,
            actions_url: self.actions_url.clone(),
            grouping,
            summaries,
            reorder,
            views,
        })
    }

    /// Narrows `query` by the search term and the filters' requested values (`requested(name)`).
    ///
    /// Returns each filter resolved for the request, in the table's order.
    async fn narrow<M: Model>(
        &self,
        mut query: db::Builder<M>,
        search: Option<&str>,
        requested: impl Fn(&str) -> Option<String> + Sync,
    ) -> laravel::Result<(db::Builder<M>, Vec<ResolvedFilter>)> {
        let options_url = self.filter_options_url.as_deref();
        let (custom, resolved_filters) = task::try_join!(
            async {
                match (&self.search, search) {
                    (TableSearch::Custom(search), Some(term)) => search.condition(term).await.map(Some),
                    _ => Ok(None),
                }
            },
            task::map(&self.filters, CONCURRENCY, |filter| {
                let requested = &requested;
                async move {
                    let value = requested(&filter.name);
                    filter.resolve(options_url, value.as_deref()).await
                }
            }),
        )?;
        if let Some(term) = search {
            let mut conditions = Vec::new();
            match &self.search {
                TableSearch::Columns | TableSearch::Custom(_) => {}
                TableSearch::FullText(search) => conditions.push(search.condition::<M>(term)?),
            }
            conditions.extend(custom);
            let like = matches!(self.search, TableSearch::Columns);
            conditions.extend(
                self.columns
                    .iter()
                    .filter(|column| column.searchable && has_column::<M>(&column.name))
                    .filter_map(|column| match &column.parents {
                        Some(parents) => parents.search(&qualified::<M>(&column.name), term),
                        None => like.then(|| col(&column.name).contains(term)),
                    }),
            );
            if !conditions.is_empty() {
                query = query.filter(db::any(conditions));
            }
        }
        for (filter, resolved) in self.filters.iter().zip(&resolved_filters) {
            if let Some(value) = &resolved.applied {
                query = filter.apply::<M>(query, value);
            }
        }
        Ok((query, resolved_filters))
    }

    /// The scoped query narrowed to the rows a [`Matching`] search and filters select.
    pub(crate) async fn matching_query<M: Model>(&self, matching: &Matching) -> laravel::Result<db::Builder<M>> {
        self.matching_rows::<M>(matching, false).await
    }

    pub(crate) async fn matching_trashed_query<M: Model>(
        &self,
        matching: &Matching,
    ) -> laravel::Result<db::Builder<M>> {
        self.matching_rows::<M>(matching, true).await
    }

    async fn matching_rows<M: Model>(&self, matching: &Matching, trashed: bool) -> laravel::Result<db::Builder<M>> {
        let search = matching
            .search
            .as_deref()
            .map(str::trim)
            .filter(|term| !term.is_empty());
        let (query, resolved) = self
            .narrow(self.base_query::<M>(), search, |name| {
                matching.filters.get(name).filter(|value| !value.is_empty()).cloned()
            })
            .await?;
        let query = if trashed {
            self.trashed_only::<M>(query)
        } else {
            self.with_trash_scope::<M>(query, &resolved)
        };
        Ok(match self.preset_condition(matching.view.as_deref()) {
            Some(condition) => query.filter(condition),
            None => query,
        })
    }

    fn applied_sort<M: Model>(&self, requested: Option<&str>) -> Option<Sort> {
        let requested = requested.and_then(|requested| {
            let (name, direction) = match requested.strip_prefix('-') {
                Some(name) => (name, Direction::Desc),
                None => (requested, Direction::Asc),
            };
            let column = self.columns.iter().find(|column| column.name == name)?;
            (column.sortable && self.order::<M>(name, direction).is_some()).then(|| Sort {
                column: name.to_owned(),
                direction,
            })
        });
        requested.or_else(|| {
            let (column, direction) = self.default_sort.as_ref()?;
            self.order::<M>(column, *direction).is_some().then(|| Sort {
                column: column.clone(),
                direction: *direction,
            })
        })
    }

    fn order<M: Model>(&self, name: &str, direction: Direction) -> Option<Order> {
        self.sort_by::<M>(name).map(|by| by.expr.order(direction))
    }

    /// What a column sorts by: its own value, its parent's label, or its child count.
    fn sort_by<M: Model>(&self, name: &str) -> Option<SortBy> {
        let column = self.columns.iter().find(|column| column.name == name);
        match column {
            Some(Column {
                counts: Some(counts), ..
            }) => Some(SortBy {
                expr: expr(counts.count_of(M::META.table, M::META.key.name())?),
                nullable: false,
            }),
            Some(Column {
                parents: Some(parents), ..
            }) if has_column::<M>(name) => Some(SortBy {
                expr: expr(parents.label_of(&qualified::<M>(name))?),
                nullable: true,
            }),
            _ => {
                let field = M::META.columns.iter().find(|field| field.name == name)?;
                let stamp = |stamp: Option<laravel::model::Stamp<M>>| stamp.is_some_and(|stamp| stamp.name == name);
                Some(SortBy {
                    expr: col(name),
                    nullable: !(field.required
                        || name == M::META.key.name()
                        || stamp(M::META.created_at)
                        || stamp(M::META.updated_at)),
                })
            }
        }
    }

    /// The columns that have a loader of one kind, with the loader.
    fn with_loader<'a, L>(&'a self, loader: fn(&'a Column) -> Option<&'a L>) -> Vec<(&'a Column, &'a L)> {
        self.columns
            .iter()
            .filter_map(|column| Some((column, loader(column)?)))
            .collect()
    }

    /// For each relationship column, the parent label by foreign key.
    async fn relationship_labels(
        &self,
        records: &[Loaded],
    ) -> laravel::Result<HashMap<String, HashMap<String, Value>>> {
        let loads = task::map(
            self.with_loader(|column| column.parents.as_ref()),
            CONCURRENCY,
            |(column, loader)| async move {
                let mut keys: Vec<Value> = records
                    .iter()
                    .filter_map(|loaded| loaded.record.get(&column.name))
                    .filter(|key| !key.is_null())
                    .cloned()
                    .collect();
                let mut seen = std::collections::HashSet::new();
                keys.retain(|key| seen.insert(key.to_string()));
                Ok::<_, laravel::Error>((column.name.clone(), loader.load(keys).await?))
            },
        )
        .await?;
        Ok(loads.into_iter().collect())
    }

    /// For each count column, the child count by parent key.
    async fn child_counts(
        &self,
        records: &[Loaded],
        key: &str,
    ) -> laravel::Result<HashMap<String, HashMap<String, i64>>> {
        let keys: Vec<Value> = records
            .iter()
            .filter_map(|loaded| loaded.record.get(key))
            .cloned()
            .collect();
        let loads = task::map(
            self.with_loader(|column| column.counts.as_ref()),
            CONCURRENCY,
            |(column, loader)| {
                let keys = keys.clone();
                async move { Ok::<_, laravel::Error>((column.name.clone(), loader.load(keys).await?)) }
            },
        )
        .await?;
        Ok(loads.into_iter().collect())
    }

    /// For each many-to-many column, the related labels by parent key.
    async fn related_labels(&self, records: &[Loaded], key: &str) -> laravel::Result<RelatedLabels> {
        let keys: Vec<Value> = records
            .iter()
            .filter_map(|loaded| loaded.record.get(key))
            .cloned()
            .collect();
        let loads = task::map(
            self.with_loader(|column| column.related.as_ref()),
            CONCURRENCY,
            |(column, loader)| {
                let keys = keys.clone();
                async move { Ok::<_, laravel::Error>((column.name.clone(), loader.load(keys).await?)) }
            },
        )
        .await?;
        Ok(loads.into_iter().collect())
    }

    async fn resolve_images(&self, rows: &mut [Row]) {
        for column in self.columns.iter().filter(|column| column.kind == "image") {
            let Some(disk) = column.props.get("disk").and_then(Value::as_str) else {
                continue;
            };
            let public = column.props.get("visibility").and_then(Value::as_str) != Some("private");
            for row in rows.iter_mut() {
                let Some(Value::String(path)) = row.values.get(&column.name) else {
                    continue;
                };
                if path.is_empty() || path.starts_with("http") || path.starts_with('/') {
                    continue;
                }
                let url = crate::uploads::url_of(disk, path, public).await;
                row.values
                    .insert(column.name.clone(), url.map_or(Value::Null, Value::String));
            }
        }
    }

    fn values(
        &self,
        record: &Map<String, Value>,
        labels: &HashMap<String, HashMap<String, Value>>,
        counts: &HashMap<String, HashMap<String, i64>>,
        related: &RelatedLabels,
        key: &str,
    ) -> Map<String, Value> {
        let mut values = pick(record, self.columns.iter().map(|column| column.name.as_str()));
        for (name, parents) in labels {
            let label = record
                .get(name)
                .and_then(|key| parents.get(&key.to_string()))
                .cloned()
                .unwrap_or(Value::Null);
            values.insert(name.clone(), label);
        }
        let parent_key = record.get(key).map(Value::to_string).unwrap_or_default();
        for (name, children) in counts {
            values.insert(name.clone(), children.get(&parent_key).copied().unwrap_or(0).into());
        }
        for (name, linked) in related {
            values.insert(
                name.clone(),
                linked.get(&parent_key).cloned().unwrap_or_default().into(),
            );
        }
        values
    }
}

/// The labels of the rows each parent is linked to, by many-to-many column and parent key.
type RelatedLabels = HashMap<String, HashMap<String, Vec<String>>>;

/// The search term and filter values that select every matching row of a table, as the client sends
/// them for a "select all matching" bulk action: `{ "search": "foo", "filters": { "status": "draft" } }`.
#[derive(Debug, Default)]
pub(crate) struct Matching {
    search: Option<String>,
    filters: HashMap<String, String>,
    view: Option<String>,
}

impl Matching {
    pub fn from_json(input: &Map<String, Value>) -> Self {
        Self {
            search: input.get("search").and_then(Value::as_str).map(str::to_owned),
            view: input.get("view").and_then(Value::as_str).map(str::to_owned),
            filters: match input.get("filters") {
                Some(Value::Object(filters)) => filters
                    .iter()
                    .filter(|(_, value)| !value.is_null())
                    .map(|(name, value)| (name.clone(), text(value)))
                    .collect(),
                _ => HashMap::new(),
            },
        }
    }
}

/// A model of the page as a record, with the row actions that are visible and authorized for it.
struct Loaded {
    record: Map<String, Value>,
    actions: Vec<RowAction>,
    bulk_actions: Vec<String>,
    /// False when the row's edit action is denied, so the row does not link to the edit page.
    editable: bool,
    meta: BTreeMap<String, CellMeta>,
}

/// The actions the request may use at all.
async fn permitted<'a>(actions: Option<&'a [Action]>, request: &Request) -> laravel::Result<Vec<&'a Action>> {
    let mut allowed = Vec::new();
    for action in actions.unwrap_or_default() {
        if action.permitted(request).await? {
            allowed.push(action);
        }
    }
    Ok(allowed)
}

async fn describe(
    actions: &[&Action],
    placement: Placement,
    labels: &RecordLabels,
    actions_url: Option<&str>,
    columns: &[Column],
    soft: bool,
) -> laravel::Result<Vec<ActionData>> {
    task::map(actions, CONCURRENCY, |action| {
        action.describe(placement, labels, actions_url, columns, soft)
    })
    .await
}

/// The column of `M`'s table, qualified so subqueries can refer to the outer row.
fn qualified<M: Model>(column: &str) -> String {
    format!("{}.{column}", M::META.table)
}

struct Sort {
    column: String,
    direction: Direction,
}

/// The expression a column sorts by, and whether it can be NULL.
struct SortBy {
    expr: db::Expr,
    nullable: bool,
}

/// The models of one page, with the paginator that found them.
enum Fetched<M> {
    Offset(Paginator<M>),
    Cursor(cursor::Page<M>),
}

/// The URL of the request with its cursor parameter set to `cursor`.
fn cursor_url(request: &Request, param: &str, cursor: &str) -> String {
    let uri = request.uri();
    let mut query = form_urlencoded::Serializer::new(String::new());
    for (key, value) in form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes()) {
        if key != param {
            query.append_pair(&key, &value);
        }
    }
    query.append_pair(param, cursor);
    format!("{}?{}", uri.path(), query.finish())
}

/// The query parameters of the request, last value winning.
struct Input(HashMap<String, String>);

impl Input {
    fn parse(request: &Request) -> Self {
        let query = request.uri().query().unwrap_or_default();
        Self(
            form_urlencoded::parse(query.as_bytes())
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect(),
        )
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str).filter(|value| !value.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn object(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn matching_reads_the_search_and_the_filter_values_as_text() {
        let matching = Matching::from_json(&object(json!({
            "search": "alpha",
            "filters": { "status": "draft", "author_id": 3, "tag": null },
        })));

        assert_eq!(matching.search.as_deref(), Some("alpha"));
        assert_eq!(matching.filters.len(), 2);
        assert_eq!(matching.filters["status"], "draft");
        assert_eq!(matching.filters["author_id"], "3");
    }

    #[test]
    fn matching_without_a_search_or_filters_selects_everything() {
        let matching = Matching::from_json(&object(json!({ "filters": "nonsense" })));

        assert_eq!(matching.search, None);
        assert!(matching.filters.is_empty());
    }
}
