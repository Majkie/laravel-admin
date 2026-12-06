use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::db::Builder;
use laravel::http::{Json, Request};
use laravel::model::{Fill, Model};
use laravel::validation::ValidatesRequest;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::form::choice::{record, text};
use crate::form::{Form, LiveResponse};
use crate::global_search::GlobalSearch;
use crate::infolist::Infolist;
use crate::live::Op;
use crate::panel::Panel;
use crate::panel::navigation::{Crumb, Tab};
use crate::resource::page::{CollectionPage, RecordPage};
use crate::resource::relation::Relation;
use crate::support::text::{humanize, humanize_type};
use crate::table::Table;
use crate::tenancy::Ownership;
use crate::widget::Widgets;

pub(crate) mod create_option;
mod erased;
mod operations;
pub(crate) mod page;
pub(crate) mod relation;
pub(crate) mod trash;
pub(crate) mod version;

pub(crate) use erased::{ErasedResource, Handle};
pub(crate) use operations::*;

/// An admin resource: a model with a form and a table.
pub trait Resource: Send + Sync + 'static {
    type Model: Model + Serialize;

    /// Validated request input that fills the model, used for both create and update.
    type Input: DeserializeOwned + ValidatesRequest + Fill<Self::Model> + Send + 'static;

    fn form(form: Form) -> Form;

    fn table(table: Table) -> Table;

    /// The URL segment after the panel path. Defaults to the model's table name.
    fn slug() -> String {
        Self::Model::META.table.to_owned()
    }

    /// The singular label, such as "Blog post".
    fn label() -> String {
        humanize_type(Self::Model::META.name)
    }

    /// The plural label, such as "Blog posts".
    fn plural_label() -> String {
        humanize(Self::Model::META.table)
    }

    fn navigation_label() -> String {
        Self::plural_label()
    }

    /// The heading the navigation item is listed under. Without one it joins the unlabelled group at the top.
    /// The order of the groups is set with [`Panel::navigation_groups`].
    fn navigation_group() -> Option<String> {
        None
    }

    /// A name from the frontend's icon registry, such as `"file"`, `"users"` or `"tags"`.
    fn navigation_icon() -> Option<String> {
        None
    }

    /// Where the item sits in its group: lower first, then in registration order.
    fn navigation_sort() -> i32 {
        0
    }

    /// The slug of another resource or page to list this item under, as a child of that item.
    ///
    /// The sidebar only expands a parent, so the parent's own page becomes the first child, "Overview".
    /// Only one level is shown; an item whose parent is hidden or itself nested is listed in its group.
    fn navigation_parent() -> Option<String> {
        None
    }

    /// Text shown next to the navigation item, such as a count of records that need attention.
    ///
    /// Runs on every full page load of every admin page, for each visible item, but not on partial
    /// reloads such as sorting or paging a table, so keep it to one cheap query.
    fn navigation_badge(request: &Request) -> impl Future<Output = laravel::Result<Option<String>>> + Send {
        let _ = request;
        async { Ok(None) }
    }

    /// Whether the resource is listed in the navigation. Its pages stay reachable; use
    /// [`can_view_any`](Self::can_view_any) to deny them.
    fn show_in_navigation(request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = request;
        async { Ok(true) }
    }

    /// A record's name in breadcrumbs and page titles. Defaults to its `title`, `name`, `label` or `email`
    /// attribute, or else "Post #3".
    fn record_title(model: &Self::Model) -> String {
        let record = record(model);
        ["title", "name", "label", "email"]
            .into_iter()
            .find_map(|attribute| {
                record
                    .get(attribute)
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
            })
            .map_or_else(
                || {
                    format!(
                        "{} #{}",
                        Self::label(),
                        text(record.get(Self::Model::META.key.name()).unwrap_or(&Value::Null))
                    )
                },
                str::to_owned,
            )
    }

    /// Whether the resource has a read-only page for each record at `{slug}/{key}`, which shows the
    /// form's fields as details, and a [`ViewAction`] in the table. A [`ViewAction`] on a resource without
    /// a view page is left out of the table, so a row never links to a missing page.
    fn has_view() -> bool {
        false
    }

    /// What the view page shows for a record. Without entries the page derives them from the form's fields.
    /// Entries read the serialized record by name, and `author.name` reads a relation, which
    /// [`view_query`](Self::view_query) must eager-load.
    /// How the resource takes part in the panel's global search (the command palette). By default it searches
    /// the table's searchable columns and the title attribute, five results at most.
    fn global_search(search: GlobalSearch<Self::Model>) -> GlobalSearch<Self::Model> {
        search
    }

    fn infolist(infolist: Infolist) -> Infolist {
        infolist
    }

    /// The query that loads the record of the view page, to eager-load the relations its entries read.
    fn view_query(query: Builder<Self::Model>) -> Builder<Self::Model> {
        query
    }

    /// Pages of the resource that are not about one record, such as `/admin/posts/import`.
    fn collection_pages() -> Vec<CollectionPage<Self>>
    where
        Self: Sized,
    {
        Vec::new()
    }

    /// Pages about one record, such as `/admin/posts/{key}/analytics`, shown as tabs next to Edit and View.
    fn record_pages() -> Vec<RecordPage<Self>>
    where
        Self: Sized,
    {
        Vec::new()
    }

    fn per_page() -> u64 {
        15
    }

    /// How this resource's rows belong to the tenant of a panel with [`tenant`](Panel::tenant): the
    /// panel only reads, lists, offers and changes the rows of the current tenant, and gives it the rows
    /// it creates. Without tenancy this has no effect.
    ///
    /// Defaults to the column named after the tenant model (`team_id` for `Team`), unless
    /// [`scoped_to_tenant`](Self::scoped_to_tenant) says the resource is not tenant data, or
    /// [`tenant_column`](Self::tenant_column) names another column. Override it for rows that belong
    /// through a parent, such as comments of a post:
    /// `Ownership::through::<Post>("post_id", Ownership::auto())`.
    ///
    /// The ownership is looked up by the model's table, so every query of the panel on this model, such as
    /// the options of a relationship field of another resource, follows it.
    fn tenant_ownership() -> Ownership {
        if !Self::scoped_to_tenant() || Self::without_tenant_scope() {
            Ownership::without_tenant_scope()
        } else if let Some(column) = Self::tenant_column() {
            Ownership::column(column)
        } else {
            Ownership::auto()
        }
    }

    /// Whether the resource is tenant data. Return false for data every tenant shares, such as countries.
    fn scoped_to_tenant() -> bool {
        true
    }

    /// Return true for data every tenant shares, such as countries: the panel does not filter its rows by
    /// tenant. The same as returning false from [`scoped_to_tenant`](Self::scoped_to_tenant).
    fn without_tenant_scope() -> bool {
        false
    }

    /// The column that holds the tenant's key, when it is not named after the tenant model.
    fn tenant_column() -> Option<String> {
        None
    }

    /// Widgets shown above the index table, loaded after the page renders.
    ///
    /// A nested index (see [`Relation::nested`]) shows them only when they are built with
    /// [`Widgets::scoped`], which counts the parent's rows; [`Widgets::new`] widgets are left out there.
    fn widgets() -> Option<Widgets> {
        None
    }

    /// Related resources shown as tables on the edit page.
    fn relations() -> Vec<Relation> {
        Vec::new()
    }

    /// Whether the request may see the resource: its navigation item, index page, and actions.
    /// Denied requests get a 403. Check the framework's policies with `request.can(..)`.
    fn can_view_any(request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = request;
        async { Ok(true) }
    }

    /// Whether the request may see this record: the view page, its custom pages, and its nested resources.
    /// Denied requests get a 403.
    fn can_view(request: &Request, model: &Self::Model) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = (request, model);
        async { Ok(true) }
    }

    /// Whether the request may open the create page and store records. Denied requests get a 403 and no create button.
    fn can_create(request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = request;
        async { Ok(true) }
    }

    /// Whether the request may edit and update this record. Denied requests get a 403, and the
    /// row has no edit link or [`EditAction`].
    fn can_update(request: &Request, model: &Self::Model) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = (request, model);
        async { Ok(true) }
    }

    /// Whether the request may delete this record, through the delete route, [`DeleteAction`], or
    /// [`DeleteBulkAction`]. Denied requests get a 403. Runs once per listed row, so keep it free of queries.
    fn can_delete(request: &Request, model: &Self::Model) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = (request, model);
        async { Ok(true) }
    }

    /// Whether the request may use [`DeleteBulkAction`] at all; the bulk button is hidden otherwise.
    /// Each selected record must also pass [`can_delete`](Self::can_delete).
    fn can_delete_any(request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = request;
        async { Ok(true) }
    }

    fn can_restore(request: &Request, model: &Self::Model) -> impl Future<Output = laravel::Result<bool>> + Send {
        Self::can_delete(request, model)
    }

    fn can_restore_any(request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = request;
        async { Ok(true) }
    }

    fn can_force_delete(request: &Request, model: &Self::Model) -> impl Future<Output = laravel::Result<bool>> + Send {
        Self::can_delete(request, model)
    }

    fn can_force_delete_any(request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send {
        let _ = request;
        async { Ok(true) }
    }

    fn mcp(mcp: crate::mcp::Mcp) -> crate::mcp::Mcp {
        mcp
    }
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Where a resource's pages live and which rows they cover: the resource's own URL, or a nested
/// one scoped to a parent record by the foreign key.
#[derive(Clone)]
pub(crate) struct Place {
    pub url: String,
    pub scope: Option<(String, Value)>,
}

impl Place {
    pub fn top<R: Resource>(panel: &Panel) -> Self {
        Self {
            url: panel.resource_url::<R>(),
            scope: None,
        }
    }

    /// A place at `url` that covers every row, such as the tenant pages.
    pub fn at(url: String) -> Self {
        Self { url, scope: None }
    }

    pub fn scoped(url: String, foreign_key: &str, value: Value) -> Self {
        Self {
            url,
            scope: Some((foreign_key.to_owned(), value)),
        }
    }

    fn of<R: Resource>(panel: &Panel, nest: Option<&Nest>) -> Self {
        nest.map_or_else(|| Self::top::<R>(panel), |nest| nest.place.clone())
    }

    fn foreign_key(&self) -> Option<&str> {
        self.scope.as_ref().map(|(foreign_key, _)| foreign_key.as_str())
    }
}

/// A resolved parent record: the nested place, the trail to the parent, and the parent's tabs.
pub(crate) struct Nest {
    pub place: Place,
    pub trail: Vec<Crumb>,
    pub tabs: Vec<Tab>,
}

impl Nest {
    /// Sets the foreign key in the request's input, whatever the client sent.
    pub fn fill(&self, request: &mut Request) {
        if let Some((foreign_key, value)) = self.place.scope.clone() {
            request.transform_input(move |input| {
                input.insert(foreign_key.clone(), value.clone());
            });
        }
    }
}
