//! Multitenancy: one panel serving several tenants (teams, workspaces, ..) from `/{path}/{tenant}/..`.
//!
//! Enable it with [`Panel::tenant`](crate::Panel::tenant) and implement [`Tenant`] on the tenant model.
//! Every route of the panel then resolves the tenant from the URL, answers 404 when it does not exist or
//! the user may not access it, and runs with that tenant *active*: every query the panel builds
//! ([`query`]) is limited to the rows the tenant owns, and every record it creates is given to the tenant.
//!
//! Ownership is declared per resource with [`Resource::tenant_ownership`](crate::Resource::tenant_ownership)
//! and is looked up by table, so a relationship field of another resource's model is scoped too.
//!
//! The scope is the *panel's*: code that queries a model directly, such as `Post::query()` in a widget,
//! is not scoped. Use [`query`] (or [`WidgetScope::query`](crate::WidgetScope::query)) there.

use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::marker::PhantomData;
use std::sync::{Arc, OnceLock};

use laravel::context::Context;
use laravel::db::{self, Builder, Condition, col};
use laravel::http::Request;
use laravel::model::{__query, Model};
use laravel::validation::DatabaseRules;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::form::choice::{has_column, record, text, to_db};
use crate::panel::Panel;
use crate::resource::BoxFuture;
use crate::support::text::humanize_type;
use crate::table::equals_condition;

mod audit;
mod domain;
mod forms;

pub use audit::TenantQueryAudit;
pub(crate) use domain::{DomainPattern, split_origin};
pub(crate) use forms::{ErasedTenantForm, Profile, Registration};

const CONTEXT_KEY: &str = "laravel_admin.tenant";

/// A tenant of a panel: the model whose rows own the panel's data, such as a `Team`.
///
/// ```ignore
/// impl Tenant for Team {
///     async fn tenants(request: &Request) -> laravel::Result<Vec<Team>> {
///         let user: Option<User> = request.user().await?;
///         match user {
///             Some(user) => user.teams().get().await,
///             None => Ok(Vec::new()),
///         }
///     }
/// }
///
/// panel.tenant::<Team>()
/// ```
///
/// Read the tenant of the request in resource hooks, actions, policies and widgets with
/// [`Tenant::current`].
pub trait Tenant: Model + Serialize + Clone + Send + Sync + 'static {
    /// The tenants the request's user may access, listed in the tenant switcher.
    fn tenants(request: &Request) -> impl Future<Output = laravel::Result<Vec<Self>>> + Send;

    /// Whether the request may enter this tenant. Checked on every request for the tenant in the URL; a
    /// denied tenant answers 404 as if it did not exist. Defaults to whether [`tenants`](Self::tenants)
    /// lists it, so override it when listing is more expensive than checking one tenant.
    fn can_access_tenant(request: &Request, tenant: &Self) -> impl Future<Output = laravel::Result<bool>> + Send {
        async move {
            let key = key_of(tenant);
            Ok(listed::<Self>(request)
                .await?
                .iter()
                .any(|listed| key_of(listed) == key))
        }
    }

    /// The column that identifies the tenant in the URL: `/admin/{slug}/posts`. Defaults to the key.
    ///
    /// Slugs must be unique and URL safe. The tenant of a request is looked up by this column.
    #[must_use]
    fn slug_column() -> Option<&'static str> {
        None
    }

    /// The column that holds a custom domain of the tenant, such as `domain`: with
    /// [`Panel::tenant_domain`](crate::Panel::tenant_domain), a request to that host is for this tenant.
    ///
    /// The value is the bare host (`app.acme.com`), unique across tenants. Defaults to no custom domains.
    #[must_use]
    fn domain_column() -> Option<&'static str> {
        None
    }

    /// The name shown in the tenant switcher. Defaults to the `name`, `title` or `label` attribute.
    fn tenant_name(&self) -> String {
        let record = record(self);
        ["name", "title", "label"]
            .into_iter()
            .find_map(|attribute| {
                record
                    .get(attribute)
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
            })
            .map_or_else(
                || format!("{} #{}", humanize_type(Self::META.name), text(&key_of(self))),
                str::to_owned,
            )
    }

    /// An image URL shown next to the name in the tenant switcher.
    fn tenant_avatar(&self) -> Option<String> {
        None
    }

    /// Runs after a tenant was created through the panel's registration page, such as to make the
    /// current user a member of it. The user is then sent to the new tenant.
    fn registered(request: &Request, tenant: &Self) -> impl Future<Output = laravel::Result<()>> + Send {
        let _ = (request, tenant);
        async { Ok(()) }
    }

    /// The tenant the request is for, inside the panel's routes: resource hooks, actions, form-state
    /// closures, policies and widgets. `None` outside a tenant URL.
    fn current(request: &Request) -> Option<&Self> {
        request.extension::<CurrentTenant>()?.model.downcast_ref()
    }
}

struct Listed<T>(Arc<tokio::sync::OnceCell<Vec<T>>>);

impl<T> Clone for Listed<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

async fn listed<T: Tenant>(request: &Request) -> laravel::Result<Vec<T>> {
    match request.extension::<Listed<T>>() {
        Some(cache) => cache.0.get_or_try_init(|| T::tenants(request)).await.cloned(),
        None => T::tenants(request).await,
    }
}

pub(super) fn key_of<T: Tenant>(tenant: &T) -> Value {
    record(tenant).get(T::META.key.name()).cloned().unwrap_or(Value::Null)
}

fn domain_of<T: Tenant>(tenant: &T) -> Option<String> {
    let column = T::domain_column()?;
    record(tenant)
        .get(column)
        .and_then(Value::as_str)
        .filter(|domain| !domain.is_empty())
        .map(str::to_owned)
}

/// The first URL segments a path-tenancy panel serves itself. A tenant with one of these as its slug
/// could never be reached, so the registration and settings pages reject them; reuse the list in your own
/// slug validation with [`is_reserved_slug`].
pub const RESERVED_SLUGS: &[&str] = &[
    "-",
    "broadcasting",
    "forgot-password",
    "login",
    "logout",
    "mcp",
    "new",
    "profile",
    "register",
    "reset-password",
    "tenant-profile",
];

/// Whether `slug` is one of the [`RESERVED_SLUGS`], ignoring case.
#[must_use]
pub fn is_reserved_slug(slug: &str) -> bool {
    RESERVED_SLUGS
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(slug))
}

fn reject_reserved_slug<T: Tenant>(panel: &Panel, values: &serde_json::Map<String, Value>) -> laravel::Result<()> {
    let Some(column) = T::slug_column().filter(|_| !panel.tenants_by_domain()) else {
        return Ok(());
    };
    match values.get(column).and_then(Value::as_str) {
        Some(slug) if is_reserved_slug(slug) => Err(laravel::validation::InvalidInput::new()
            .with(
                column,
                crate::i18n::lang::trans_with("tenant.reserved_slug", [("slug", slug)]),
            )
            .into()),
        _ => Ok(()),
    }
}

fn slug_of<T: Tenant>(tenant: &T) -> String {
    let record = record(tenant);
    text(
        record
            .get(T::slug_column().unwrap_or_else(|| T::META.key.name()))
            .unwrap_or(&Value::Null),
    )
}

/// How the rows of a model belong to the tenant.
///
/// A resource declares it with [`Resource::tenant_ownership`](crate::Resource::tenant_ownership); the
/// default is [`Auto`](Self::Auto).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Ownership {
    /// The column named after the tenant model and its key (`team_id` for `Team`).
    Auto,
    /// A column that holds the tenant's key. Creates set it, forms do not show it, and every query
    /// filters on it.
    Column(String),
    /// Rows that belong to the tenant through a parent: `column` references the parent's key, and the
    /// parent is owned as `parent` says. Queries filter on the parent's rows; a create must name a parent
    /// the tenant owns, which the form's relationship options and the server check both enforce.
    Through {
        column: String,
        table: String,
        key: String,
        parent: Box<Ownership>,
    },
    /// Not tenant data; queries are not filtered.
    Unscoped,
}

impl Ownership {
    /// The column named after the tenant model, such as `team_id`.
    #[must_use]
    pub const fn auto() -> Self {
        Self::Auto
    }

    /// A column that holds the tenant's key.
    #[must_use]
    pub fn column(column: impl Into<String>) -> Self {
        Self::Column(column.into())
    }

    /// Rows owned through `column`, which references a row of `P` that is owned as `parent` says:
    ///
    /// ```ignore
    /// // comments.post_id -> posts, which have a team_id
    /// Ownership::through::<Post>("post_id", Ownership::auto())
    /// ```
    #[must_use]
    pub fn through<P: Model>(column: impl Into<String>, parent: Self) -> Self {
        Self::Through {
            column: column.into(),
            table: P::META.table.to_owned(),
            key: P::META.key.name().to_owned(),
            parent: Box::new(parent),
        }
    }

    /// Not tenant data.
    #[must_use]
    pub const fn none() -> Self {
        Self::Unscoped
    }

    /// Data every tenant shares, such as countries: the same as [`none`](Self::none).
    #[must_use]
    pub const fn shared() -> Self {
        Self::Unscoped
    }

    /// Data every tenant shares, such as countries: queries are not filtered by tenant.
    #[must_use]
    pub const fn without_tenant_scope() -> Self {
        Self::Unscoped
    }

    fn resolve(self, table: &str, tenancy: &Resolver) -> Self {
        match self {
            Self::Auto if table == tenancy.table => Self::Column(tenancy.key.clone()),
            Self::Auto => Self::Column(tenancy.column.clone()),
            Self::Through {
                column,
                table: parent_table,
                key,
                parent,
            } => {
                let parent = Box::new(parent.resolve(&parent_table, tenancy));
                Self::Through {
                    column,
                    table: parent_table,
                    key,
                    parent,
                }
            }
            other => other,
        }
    }

    /// The tenant column a form must not show, when the tenant owns rows directly.
    fn column_name(&self) -> Option<&str> {
        match self {
            Self::Column(column) => Some(column),
            _ => None,
        }
    }
}

/// What resolving [`Ownership::Auto`] needs to know about the tenant model.
pub(crate) struct Resolver {
    table: String,
    key: String,
    column: String,
}

/// `table.column = tenant`, or the parent's rows for an indirect owner.
fn condition(ownership: &Ownership, table: &str, tenant: &Value) -> Option<Condition> {
    match ownership {
        Ownership::Column(column) => Some(col(format!("{table}.{column}")).eq(to_db(tenant))),
        Ownership::Through {
            column,
            table: parent_table,
            key,
            parent,
        } => {
            let parents = db::table(parent_table.as_str()).select([key.as_str()]);
            let parents = match condition(parent, parent_table, tenant) {
                Some(parent) => parents.filter(parent),
                None => parents,
            };
            Some(col(format!("{table}.{column}")).is_in(parents))
        }
        Ownership::Auto | Ownership::Unscoped => None,
    }
}

/// The tenant a request runs with, kept in the request's context for every query the panel builds. Lazy
/// props, deferred widgets and the tasks the panel spawns share it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Active {
    key: Value,
    slug: String,
    #[serde(default)]
    origin: Option<String>,
    /// The owned tables, resolved.
    tables: HashMap<String, Ownership>,
}

pub(crate) fn active() -> Option<Active> {
    Context::current()?;
    laravel::context::get_hidden(CONTEXT_KEY)
}

pub(crate) fn active_key() -> Option<String> {
    active().map(|active| crate::form::choice::text(&active.key))
}

/// The slug of the active tenant, for the URLs the panel builds.
pub(crate) fn active_slug() -> Option<String> {
    active().map(|active| active.slug)
}

pub(crate) fn active_origin() -> Option<String> {
    active().and_then(|active| active.origin)
}

/// The filter that limits `table` to the active tenant's rows, or none when no tenant is active or the
/// table is not tenant data.
pub fn table_condition(table: &str) -> Option<Condition> {
    let active = active()?;
    condition(active.tables.get(table)?, table, &active.key)
}

/// The query of `M`, limited to the active tenant's rows when `M`'s table is tenant data.
///
/// This is the one place the panel starts a model query from, so a table, a record lookup, a count, a
/// widget or a bulk action never sees another tenant's rows. Without a tenant (a panel without
/// tenancy, or outside its routes) it is `M::query()`.
pub fn query<M: Model>() -> Builder<M> {
    let query = __query::<M>();
    match table_condition(M::META.table) {
        Some(condition) => query.filter(condition),
        None => query,
    }
}

pub fn unique<M, C>(column: laravel::model::Column<M, C>) -> laravel::validation::Unique
where
    M: Model,
    C: serde::de::DeserializeOwned + Into<db::Value<'static>>,
{
    laravel::validation::Rule::unique(column).filter(table_condition(M::META.table))
}

/// Sets the tenant column in the request's input, whatever the client sent, for a create or an update.
pub(crate) fn associate<M: Model>(request: &mut Request) {
    let Some(active) = active() else { return };
    let Some(column) = active.tables.get(M::META.table).and_then(Ownership::column_name) else {
        return;
    };
    let (column, key) = (column.to_owned(), active.key);
    request.transform_input(move |input| {
        input.insert(column.clone(), key.clone());
    });
}

/// The tenant column of `M`, which its forms leave out.
pub(crate) fn hidden_column<M: Model>() -> Option<String> {
    active()?
        .tables
        .get(M::META.table)
        .and_then(Ownership::column_name)
        .map(str::to_owned)
}

/// Refuses a record whose owner is not the active tenant's: a created row whose input did not fill the
/// tenant column, or one that names a parent of another tenant.
pub(crate) fn guard<M: Model + Serialize>(model: &M) -> laravel::Result<()> {
    let Some(active) = active() else { return Ok(()) };
    match active.tables.get(M::META.table) {
        Some(Ownership::Column(column)) => {
            let record = record(model);
            if text(record.get(column).unwrap_or(&Value::Null)) == text(&active.key) {
                Ok(())
            } else {
                Err(laravel::Error::msg(format!(
                    "the input of `{}` must fill its tenant column `{column}`",
                    M::META.name
                )))
            }
        }
        _ => Ok(()),
    }
}

/// For a row owned through a parent: the parent the input names must belong to the active tenant.
pub(crate) async fn guard_parent<M: Model>(input: &serde_json::Map<String, Value>) -> laravel::Result<()> {
    let Some(active) = active() else { return Ok(()) };
    let Some(Ownership::Through {
        column,
        table,
        key,
        parent,
    }) = active.tables.get(M::META.table)
    else {
        return Ok(());
    };
    let Some(given) = input.get(column).filter(|value| !value.is_null()) else {
        return Ok(());
    };
    let mut parents = db::table(table.as_str())
        .select([key.as_str()])
        .filter(col(key).eq(to_db(given)));
    if let Some(owned) = condition(parent, table, &active.key) {
        parents = parents.filter(owned);
    }
    if parents.exists().await? {
        Ok(())
    } else {
        Err(laravel::abort(404))
    }
}

/// A tenant as the switcher lists it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary {
    pub key: Value,
    pub slug: String,
    pub name: String,
    pub avatar: Option<String>,
    #[serde(skip)]
    pub domain: Option<String>,
}

impl Summary {
    fn of<T: Tenant>(tenant: &T) -> Self {
        Self {
            key: key_of(tenant),
            slug: slug_of(tenant),
            name: tenant.tenant_name(),
            avatar: tenant.tenant_avatar(),
            domain: domain_of(tenant),
        }
    }
}

/// The tenant of a request, in the request's extensions: the model, for [`Tenant::current`], and how the
/// switcher shows it.
#[derive(Clone)]
pub(crate) struct CurrentTenant {
    model: Arc<dyn Any + Send + Sync>,
    pub summary: Summary,
}

pub(crate) trait ErasedTenant: Send + Sync {
    fn resolver(&self) -> Resolver;
    /// The tenant with this URL slug that the request may access, or none.
    fn resolve<'a>(
        &'a self,
        request: &'a Request,
        slug: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<CurrentTenant>>>;
    fn list<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<Vec<Summary>>>;
    fn remember_listing(&self, request: &mut Request);
    fn has_domains(&self) -> bool;
    fn resolve_domain<'a>(
        &'a self,
        request: &'a Request,
        host: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<CurrentTenant>>>;
    fn domain_exists<'a>(&'a self, host: &'a str) -> BoxFuture<'a, laravel::Result<bool>>;
}

struct Model_<T>(PhantomData<fn() -> T>);

impl<T: Tenant> ErasedTenant for Model_<T> {
    fn resolver(&self) -> Resolver {
        let name = humanize_type(T::META.name).replace(' ', "_").to_lowercase();
        Resolver {
            table: T::META.table.to_owned(),
            key: T::META.key.name().to_owned(),
            column: format!("{name}_{}", T::META.key.name()),
        }
    }

    fn resolve<'a>(
        &'a self,
        request: &'a Request,
        slug: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<CurrentTenant>>> {
        Box::pin(async move {
            let accessible = listed::<T>(request).await?;
            let found = match accessible.iter().find(|tenant| slug_of(*tenant) == slug) {
                Some(tenant) => Some(tenant.clone()),
                None => match T::slug_column() {
                    Some(column) => {
                        __query::<T>()
                            .filter(equals_condition::<T>(column, &Value::String(slug.to_owned())))
                            .first()
                            .await?
                    }
                    None => {
                        let parsed: Option<<T as Model>::Key> = serde_json::from_str(slug)
                            .or_else(|_| serde_json::from_value(Value::String(slug.to_owned())))
                            .ok();
                        match parsed {
                            Some(key) => __query::<T>().find(key).await?,
                            None => None,
                        }
                    }
                },
            };
            let Some(tenant) = found else { return Ok(None) };
            if !T::can_access_tenant(request, &tenant).await? {
                return Ok(None);
            }
            Ok(Some(CurrentTenant {
                summary: Summary::of(&tenant),
                model: Arc::new(tenant),
            }))
        })
    }

    fn list<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<Vec<Summary>>> {
        Box::pin(async move { Ok(listed::<T>(request).await?.iter().map(Summary::of).collect()) })
    }

    fn remember_listing(&self, request: &mut Request) {
        request
            .extensions_mut()
            .insert(Listed::<T>(Arc::new(tokio::sync::OnceCell::new())));
    }

    fn has_domains(&self) -> bool {
        T::domain_column().is_some()
    }

    fn domain_exists<'a>(&'a self, host: &'a str) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            let Some(column) = T::domain_column() else {
                return Ok(false);
            };
            __query::<T>()
                .filter(equals_condition::<T>(column, &Value::String(host.to_lowercase())))
                .exists()
                .await
        })
    }

    fn resolve_domain<'a>(
        &'a self,
        request: &'a Request,
        host: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<CurrentTenant>>> {
        Box::pin(async move {
            let Some(column) = T::domain_column() else {
                return Ok(None);
            };
            let found = __query::<T>()
                .filter(equals_condition::<T>(column, &Value::String(host.to_lowercase())))
                .first()
                .await?;
            let Some(tenant) = found else { return Ok(None) };
            if !T::can_access_tenant(request, &tenant).await? {
                return Ok(None);
            }
            Ok(Some(CurrentTenant {
                summary: Summary::of(&tenant),
                model: Arc::new(tenant),
            }))
        })
    }
}

/// The tenancy a panel is configured with.
#[derive(Clone)]
pub(crate) struct Tenancy {
    model: Arc<dyn ErasedTenant>,
    pub registration: Option<Arc<dyn ErasedTenantForm>>,
    pub profile: Option<Arc<dyn ErasedTenantForm>>,
    /// The owned tables, resolved once from the panel's resources when the first request needs them.
    tables: Arc<OnceLock<HashMap<String, Ownership>>>,
}

impl Tenancy {
    pub fn new<T: Tenant>() -> Self {
        Self {
            model: Arc::new(Model_::<T>(PhantomData)),
            registration: None,
            profile: None,
            tables: Arc::new(OnceLock::new()),
        }
    }

    pub fn tables(&self, build: impl FnOnce(&Resolver) -> HashMap<String, Ownership>) -> &HashMap<String, Ownership> {
        self.tables.get_or_init(|| build(&self.model.resolver()))
    }

    pub fn remember_listing(&self, request: &mut Request) {
        self.model.remember_listing(request);
    }

    pub async fn resolve(&self, request: &Request, slug: &str) -> laravel::Result<Option<CurrentTenant>> {
        self.model.resolve(request, slug).await
    }

    pub async fn list(&self, request: &Request) -> laravel::Result<Vec<Summary>> {
        self.model.list(request).await
    }

    pub async fn is_tenant_host(&self, request: &Request, pattern: &DomainPattern) -> laravel::Result<bool> {
        let host = request.host();
        if pattern.slug(&host).is_some() {
            return Ok(true);
        }
        self.model.domain_exists(&host).await
    }

    pub async fn resolve_host(
        &self,
        request: &Request,
        pattern: &DomainPattern,
    ) -> laravel::Result<Option<CurrentTenant>> {
        let host = request.host();
        if let Some(slug) = pattern.slug(&host) {
            return self.model.resolve(request, &slug).await;
        }
        if self.model.has_domains() {
            return self.model.resolve_domain(request, &host).await;
        }
        Ok(None)
    }
}

/// Makes the tenant active for the rest of the request.
pub(crate) fn enter(request: &mut Request, current: CurrentTenant, tables: HashMap<String, Ownership>) {
    enter_at(request, current, tables, None);
}

pub(crate) fn enter_at(
    request: &mut Request,
    current: CurrentTenant,
    tables: HashMap<String, Ownership>,
    origin: Option<String>,
) {
    laravel::context::add_hidden(
        CONTEXT_KEY,
        Active {
            key: current.summary.key.clone(),
            slug: current.summary.slug.clone(),
            origin,
            tables,
        },
    );
    request.extensions_mut().insert(current);
}

/// Copies the tenant to a request built from another, such as the copy widgets receive.
pub(crate) fn carry(from: &Request, to: &mut Request) {
    if let Some(current) = from.extension::<CurrentTenant>() {
        to.extensions_mut().insert(current.clone());
    }
}

pub(crate) fn summary(request: &Request) -> Option<Summary> {
    request
        .extension::<CurrentTenant>()
        .map(|current| current.summary.clone())
}

/// Resolves a resource's ownership into `(table, ownership)`, checking that the model has the column.
pub(crate) fn resolve_ownership<M: Model>(ownership: Ownership, resolver: &Resolver) -> (String, Ownership) {
    let table = M::META.table.to_owned();
    let ownership = ownership.resolve(&table, resolver);
    if let Ownership::Column(column) | Ownership::Through { column, .. } = &ownership {
        assert!(
            has_column::<M>(column),
            "the model `{}` has no column `{column}` to tie its rows to a tenant: add it, name another with \
             `Resource::tenant_column`, or opt out with `Resource::scoped_to_tenant`",
            M::META.name
        );
    }
    (table, ownership)
}

/// The URL segment of a tenant.
pub(crate) fn segment(slug: &str) -> String {
    form_urlencoded::byte_serialize(slug.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}
