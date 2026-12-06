use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use laravel::http::Request;
use laravel::inertia::{self, Page, Props};
use laravel::task;
use serde_json::{Value, json};

use crate::access::pages::{AccessTokensPage, ActivityPage};
use crate::live::LiveOptions;
use crate::notification::Inbox;
use crate::page::{self, ErasedPage};
use crate::panel::navigation::{
    AdminUser, Candidate, Crumb, NavMeta, NavigationItem, UserLoader, assemble, breadcrumbs, user_loader,
};
use crate::resource::{ErasedResource, Handle, Resource, render_with};
use crate::tenancy::{self, Ownership, Profile, Registration, Tenancy, Tenant};
use crate::widget::{DashboardFilters, LazyWidget, Widget, WidgetScope, Widgets};

pub(crate) mod navigation;
pub(crate) mod plugin;
pub(crate) mod registry;
pub(crate) mod theme;

/// How many resources check their visibility, badge, or count at once.
const NAVIGATION_CONCURRENCY: usize = 8;

#[derive(Clone)]
pub(crate) enum Entry {
    Resource(Arc<dyn ErasedResource>),
    Page(Arc<dyn ErasedPage>),
}

impl Entry {
    fn slug(&self) -> String {
        match self {
            Self::Resource(resource) => resource.slug(),
            Self::Page(page) => page.slug(),
        }
    }

    fn nav(&self) -> NavMeta {
        match self {
            Self::Resource(resource) => resource.nav(),
            Self::Page(page) => page.nav(),
        }
    }

    async fn visible_to(&self, request: &Request) -> laravel::Result<bool> {
        match self {
            Self::Resource(resource) => resource.visible(request).await,
            Self::Page(page) => page.visible(request).await,
        }
    }

    async fn badge(&self, request: &Request) -> laravel::Result<Option<String>> {
        match self {
            Self::Resource(resource) => resource.badge(request).await,
            Self::Page(page) => page.badge(request).await,
        }
    }
}

/// An admin panel: where it lives, what it is called, and the resources and pages it serves.
///
/// Routes require an authenticated user unless the panel is a [`guest`](Self::guest) panel.
#[derive(Clone)]
pub struct Panel {
    path: String,
    name: String,
    guest: bool,
    entries: Vec<Entry>,
    widgets: Option<Widgets>,
    widget_slots: Vec<LazyWidget>,
    dashboard_filters: Option<DashboardFilters>,
    groups: Vec<String>,
    links: Vec<NavigationItem>,
    user: Option<UserLoader>,
    notifications: Option<DatabaseNotifications>,
    live: Option<LiveOptions>,
    access_tokens: bool,
    activity_log: bool,
    activity_viewer: Option<Gate>,
    tokens_gate: Option<Gate>,
    saved_views: bool,
    tenancy: Option<Tenancy>,
    tenant_domain: Option<tenancy::DomainPattern>,
    timezone: Option<String>,
    upload_megabytes: Option<usize>,
    pub(crate) identity: crate::panel::plugin::Identity,
    pub(crate) lang: crate::i18n::lang::Config,
    pub(crate) theme: crate::panel::theme::Theme,
    pub(crate) mcp: crate::mcp::Config,
    pub(crate) ai: crate::ai::Config,
    pub(crate) auth: crate::auth::AuthPages,
}

pub(crate) type Gate =
    Arc<dyn Fn(AdminUser, Arc<Request>) -> crate::resource::BoxFuture<'static, laravel::Result<bool>> + Send + Sync>;

/// What a panel with database notifications configures.
#[derive(Clone, Copy, Default)]
pub(crate) struct DatabaseNotifications {
    polling: Option<Duration>,
    broadcast: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            path: "/admin".into(),
            name: "Admin".into(),
            guest: false,
            entries: Vec::new(),
            widgets: None,
            widget_slots: Vec::new(),
            dashboard_filters: None,
            groups: Vec::new(),
            links: Vec::new(),
            user: None,
            notifications: None,
            live: None,
            access_tokens: false,
            activity_log: false,
            activity_viewer: None,
            tokens_gate: None,
            saved_views: false,
            tenancy: None,
            tenant_domain: None,
            timezone: None,
            upload_megabytes: None,
            identity: crate::panel::plugin::Identity::default(),
            lang: crate::i18n::lang::Config::default(),
            theme: crate::panel::theme::Theme::default(),
            mcp: crate::mcp::Config::default(),
            ai: crate::ai::Config::default(),
            auth: crate::auth::AuthPages::default(),
        }
    }
}

impl Panel {
    /// The URL prefix of the panel, such as `/admin`.
    #[must_use]
    pub fn path(mut self, path: impl AsRef<str>) -> Self {
        self.path = format!("/{}", path.as_ref().trim_matches('/'))
            .trim_end_matches('/')
            .to_owned();
        self
    }

    /// The name shown in the panel's header.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Serves the panel to guests instead of requiring authentication. It cannot be combined with
    /// [`login`](Self::login), which gates the panel behind its login page: that panics when the panel boots.
    #[must_use]
    pub fn guest(mut self) -> Self {
        self.guest = true;
        self
    }

    /// Orders the navigation groups, such as `["Content", "Settings"]`. Groups that are not listed
    /// follow in the order their first item was registered; items without a group come first.
    #[must_use]
    pub fn navigation_groups<S: Into<String>>(mut self, groups: impl IntoIterator<Item = S>) -> Self {
        self.groups = groups.into_iter().map(Into::into).collect();
        self
    }

    /// Adds a custom link to the navigation, such as the documentation.
    #[must_use]
    pub fn navigation_item(mut self, item: NavigationItem) -> Self {
        self.links.push(item);
        self
    }

    /// Shows the signed-in user in the sidebar. The closure runs for every full page load.
    ///
    /// The user model belongs to the application, so the panel cannot read it: load it in the closure,
    /// with `request.user::<User>()`, and return `None` for guests.
    ///
    /// ```ignore
    /// panel.user(|request| async move {
    ///     let user: Option<User> = request.user().await?;
    ///     Ok(user.map(|user| AdminUser::new(user.name).email(user.email).logout_url("/logout")))
    /// })
    /// ```
    #[must_use]
    pub fn user<F, Fut>(mut self, user: F) -> Self
    where
        F: Fn(Arc<Request>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<AdminUser>>> + Send + 'static,
    {
        self.user = Some(user_loader(user));
        self
    }

    /// Shows a bell in the header with the signed-in user's stored [`Notification`](crate::Notification)s,
    /// sent with [`send_to`](crate::Notification::send_to). The panel registers the migration of the
    /// `admin_notifications` table, so run `migrate` after enabling it.
    ///
    /// The panel needs to know whose inbox to show: [`user`](Self::user) must return an [`AdminUser`]
    /// with its [`id`](AdminUser::id). Without one the bell is hidden and the endpoints answer 403.
    ///
    /// ```ignore
    /// panel
    ///     .user(|request| async move {
    ///         let user: Option<User> = request.user().await?;
    ///         Ok(user.map(|user| AdminUser::new(user.name).id(user.id)))
    ///     })
    ///     .database_notifications()
    /// ```
    ///
    /// The unread count is one query per full page load, next to the other shared props. The list loads
    /// when the bell opens, 15 at a time, from `GET {path}/notifications`.
    #[must_use]
    pub fn database_notifications(mut self) -> Self {
        self.notifications.get_or_insert_with(DatabaseNotifications::default);
        self
    }

    /// Enables [`database_notifications`](Self::database_notifications) and has the browser ask for new
    /// ones every `interval` while the tab is visible. Without it the count refreshes with each page visit.
    #[must_use]
    pub fn database_notifications_polling(mut self, interval: Duration) -> Self {
        let broadcast = self.notifications.is_some_and(|config| config.broadcast);
        self.notifications = Some(DatabaseNotifications {
            polling: Some(interval),
            broadcast,
        });
        self
    }

    #[must_use]
    pub fn database_notifications_broadcast(mut self) -> Self {
        let config = self.notifications.get_or_insert_with(DatabaseNotifications::default);
        config.broadcast = true;
        config.polling.get_or_insert(Duration::from_secs(30));
        self
    }

    pub(crate) fn broadcasts_notifications(&self) -> bool {
        self.notifications.is_some_and(|config| config.broadcast)
    }

    #[must_use]
    pub fn live(self) -> Self {
        self.live_with(|live| live)
    }

    #[must_use]
    pub fn live_with(mut self, configure: impl FnOnce(LiveOptions) -> LiveOptions) -> Self {
        self.live = Some(configure(LiveOptions::default()));
        self
    }

    pub(crate) fn live_options(&self) -> Option<LiveOptions> {
        self.live
    }

    pub(crate) fn broadcasts_live(&self) -> bool {
        self.live.is_some() && crate::notification::broadcast::connected()
    }

    pub(crate) fn find_resource(&self, slug: &str) -> Option<Arc<dyn ErasedResource>> {
        let mut pending: Vec<Arc<dyn ErasedResource>> = self
            .entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Resource(resource) => Some(Arc::clone(resource)),
                Entry::Page(_) => None,
            })
            .collect();
        let mut seen = std::collections::HashSet::new();
        while let Some(resource) = pending.pop() {
            let found = resource.slug();
            if found == slug {
                return Some(resource);
            }
            if seen.insert(found) {
                pending.extend(resource.related());
            }
        }
        None
    }

    #[must_use]
    pub fn access_tokens(mut self) -> Self {
        if !self.access_tokens {
            self.access_tokens = true;
            self = self.push(Entry::Page(Arc::new(AccessTokensPage)));
        }
        self
    }

    #[must_use]
    pub fn activity_log(mut self) -> Self {
        if !self.activity_log {
            self.activity_log = true;
            self = self.push(Entry::Page(Arc::new(ActivityPage)));
        }
        self
    }

    /// Lets each signed-in user save the filters, sort, grouping, and columns of a resource's table as named
    /// views, shown as tabs above the table. Views are stored per user in `admin_table_views`, so run
    /// `migrate` after enabling this, and [`user`](Self::user) must return an [`AdminUser`] with an
    /// [`id`](AdminUser::id).
    #[must_use]
    pub fn saved_views(mut self) -> Self {
        self.saved_views = true;
        self
    }

    pub(crate) fn uses_imports(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| matches!(entry, Entry::Resource(resource) if resource.uses_imports()))
    }

    pub(crate) fn has_saved_views(&self) -> bool {
        self.saved_views
    }

    /// Serves the panel for several tenants, such as teams: every URL becomes `{path}/{tenant}/..`.
    ///
    /// The tenant of a URL is looked up with [`Tenant::slug_column`] and must be allowed by
    /// [`Tenant::can_access_tenant`], or the request is a 404. Everything the panel reads is limited to
    /// the tenant's rows, and what it creates is given to the tenant; see [`Resource::tenant_ownership`].
    /// A visit to the bare panel path redirects to the user's last or first tenant.
    ///
    /// The panel is not a [`guest`](Self::guest) panel in spirit: tenants come from the signed-in user, so
    /// [`Tenant::tenants`] decides who sees what.
    #[must_use]
    pub fn tenant<T: Tenant>(mut self) -> Self {
        self.tenancy = Some(Tenancy::new::<T>());
        self
    }

    /// Identifies the tenant by the request's host instead of a URL segment: `panel.tenant_domain("{tenant}.example.com")`
    /// serves `acme.example.com/admin/posts` for the tenant whose [`slug_column`](Tenant::slug_column) is `acme`.
    ///
    /// A tenant model that names a [`domain_column`](Tenant::domain_column) is also reachable on its own host
    /// (`app.acme.com`). The bare panel path on any other host sends the user to a tenant's address, and the
    /// registration page lives there too. Every URL the panel builds stays on the current tenant's host, and
    /// the tenant switcher links to the other tenants' hosts.
    ///
    /// Share the session between the hosts with the session cookie's `domain` (`.example.com`), and add custom
    /// domains to the trusted hosts.
    ///
    /// # Panics
    ///
    /// Panics when the pattern has no `{tenant}`.
    #[must_use]
    pub fn tenant_domain(mut self, pattern: impl AsRef<str>) -> Self {
        self.tenant_domain = Some(tenancy::DomainPattern::parse(pattern.as_ref()));
        self
    }

    /// Serves a "New team" page at `{path}/new`, built from resource `R` of the tenant model: its form,
    /// input and [`can_create`](Resource::can_create). The resource is not listed in the navigation. The
    /// user lands on the new tenant, after [`Tenant::registered`] had its say.
    ///
    /// The form's fields should be plain inputs: relationship searches and live reactions need endpoints
    /// the registration page does not have. A tenant with the slug `new` cannot be reached.
    ///
    /// # Panics
    ///
    /// Panics when the panel has no [`tenant`](Self::tenant) yet.
    #[must_use]
    pub fn tenant_registration<R: Resource>(mut self) -> Self
    where
        R::Model: Tenant,
    {
        self.tenancy_mut().registration = Some(Arc::new(Registration::<R>::new()));
        self
    }

    /// Serves a "Team settings" page at `{path}/{tenant}/profile` that edits the current tenant with
    /// resource `R` of the tenant model, and links it from the tenant switcher.
    ///
    /// # Panics
    ///
    /// Panics when the panel has no [`tenant`](Self::tenant) yet.
    #[must_use]
    pub fn tenant_profile<R: Resource>(mut self) -> Self
    where
        R::Model: Tenant,
    {
        self.tenancy_mut().profile = Some(Arc::new(Profile::<R>::new()));
        self
    }

    fn tenancy_mut(&mut self) -> &mut Tenancy {
        self.tenancy
            .as_mut()
            .expect("call `Panel::tenant` before `tenant_registration` and `tenant_profile`")
    }

    /// Adds a resource, listed in the navigation in registration order.
    ///
    /// # Panics
    ///
    /// Panics when another resource or page already uses the slug.
    #[must_use]
    pub fn resource<R: Resource>(self) -> Self {
        self.push(Entry::Resource(Arc::new(Handle::<R>::new())))
    }

    /// Adds a custom page, listed in the navigation after the resources.
    ///
    /// # Panics
    ///
    /// Panics when another resource or page already uses the slug.
    #[must_use]
    pub fn page<P: page::Page>(self) -> Self {
        self.push(Entry::Page(Arc::new(Handle::<P>::new())))
    }

    /// Adds a custom page with a form, listed in the navigation like [`page`](Self::page). The panel serves
    /// the form, its live updates, validation, header actions, and `save`.
    ///
    /// # Panics
    ///
    /// Panics when another resource or page already uses the slug.
    #[must_use]
    pub fn form_page<P: crate::page::form::FormPage>(self) -> Self {
        self.push(Entry::Page(Arc::new(crate::page::form::FormHandle::<P>::new())))
    }

    /// Shows widgets on the dashboard. They load after the page renders, as a deferred prop.
    ///
    /// The closure receives an owned copy of the request and returns the widgets:
    /// `panel.widgets(|request| async move { Ok(vec![Stat::make("Posts", 3).into()]) })`.
    #[must_use]
    pub fn widgets<F, Fut>(mut self, widgets: F) -> Self
    where
        F: Fn(Request) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Vec<Widget>>> + Send + 'static,
    {
        self.widgets = Some(Widgets::new(widgets));
        self
    }

    /// Like [`widgets`](Self::widgets), for widgets that read the dashboard's filters from the [`WidgetScope`].
    #[must_use]
    pub fn scoped_widgets<F, Fut>(mut self, widgets: F) -> Self
    where
        F: Fn(Request, WidgetScope) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Vec<Widget>>> + Send + 'static,
    {
        self.widgets = Some(Widgets::scoped(widgets));
        self
    }

    /// Adds a widget that loads in its own request, next to the batch from [`widgets`](Self::widgets).
    #[must_use]
    pub fn widget(mut self, widget: LazyWidget) -> Self {
        self.widget_slots.push(widget);
        self
    }

    /// A filter bar above the dashboard widgets. Its values live in the URL and reach every widget
    /// through the [`WidgetScope`]; changing one reloads only the widgets.
    ///
    /// `panel.dashboard_filters(|filters| filters.filter(DashboardFilter::date_range("period")))`
    #[must_use]
    pub fn dashboard_filters(mut self, build: impl FnOnce(DashboardFilters) -> DashboardFilters) -> Self {
        self.dashboard_filters = Some(build(DashboardFilters::new()));
        self
    }

    fn push(mut self, entry: Entry) -> Self {
        let slug = entry.slug();
        assert!(
            self.entry(&slug).is_none(),
            "the admin panel already has a resource or page with the slug `{slug}`"
        );
        self.entries.push(entry);
        self
    }

    /// Shows and edits date-times in the IANA zone `timezone`, such as `Europe/Berlin`, unless a field or
    /// column sets its own. Values stay UTC in the database and in requests. Without it the panel uses UTC.
    ///
    /// # Panics
    ///
    /// Panics when `timezone` is not a known zone.
    #[must_use]
    pub fn timezone(mut self, timezone: impl Into<String>) -> Self {
        self.timezone = Some(crate::i18n::timezone::checked(timezone));
        self
    }

    /// Shows and edits date-times in each user's own browser zone.
    #[must_use]
    pub fn browser_timezone(mut self) -> Self {
        self.timezone = Some(crate::i18n::timezone::BROWSER.into());
        self
    }

    pub(crate) fn attach_user(&self, request: &mut Request) {
        if request.extension::<crate::action::PanelUser>().is_some() {
            return;
        }
        if let Some(user) = &self.user {
            request
                .extensions_mut()
                .insert(crate::action::PanelUser(crate::panel::navigation::once_per_request(
                    user.clone(),
                )));
        }
    }

    fn user_loader_for(&self, request: &Request) -> Option<UserLoader> {
        request
            .extension::<crate::action::PanelUser>()
            .map(|user| user.0.clone())
            .or_else(|| self.user.clone())
    }

    pub(crate) fn title(&self) -> &str {
        &self.name
    }

    pub(crate) fn default_user(&mut self, loader: UserLoader) {
        self.user.get_or_insert(loader);
    }

    #[must_use]
    pub fn activity_log_visible_to<F, Fut>(mut self, allowed: F) -> Self
    where
        F: Fn(AdminUser, Arc<Request>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<bool>> + Send + 'static,
    {
        self.activity_viewer = Some(Arc::new(move |user, request| Box::pin(allowed(user, request))));
        self.activity_log()
    }

    #[must_use]
    pub fn access_tokens_allowed_for<F, Fut>(mut self, allowed: F) -> Self
    where
        F: Fn(AdminUser, Arc<Request>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<bool>> + Send + 'static,
    {
        self.tokens_gate = Some(Arc::new(move |user, request| Box::pin(allowed(user, request))));
        self.access_tokens()
    }

    pub(crate) async fn sees_all_activity(&self, user: &AdminUser, request: &Arc<Request>) -> laravel::Result<bool> {
        match &self.activity_viewer {
            Some(allowed) => allowed(user.clone(), Arc::clone(request)).await,
            None => Ok(false),
        }
    }

    pub(crate) async fn may_use_tokens(&self, user: &AdminUser, request: &Arc<Request>) -> laravel::Result<bool> {
        match &self.tokens_gate {
            Some(allowed) => allowed(user.clone(), Arc::clone(request)).await,
            None => Ok(true),
        }
    }

    pub(crate) fn has_access_tokens(&self) -> bool {
        self.access_tokens
    }

    pub(crate) fn has_activity_log(&self) -> bool {
        self.activity_log
    }

    pub(crate) fn has_mcp(&self) -> bool {
        self.mcp.is_enabled()
    }

    pub(crate) async fn current_user(&self, request: &Arc<Request>) -> laravel::Result<Option<AdminUser>> {
        match self.user_loader_for(request) {
            Some(user) => user(Arc::clone(request)).await,
            None => Ok(None),
        }
    }

    pub(crate) fn has_database_notifications(&self) -> bool {
        self.notifications.is_some()
    }

    /// The inbox of the signed-in user; 403 when the panel cannot tell who that is.
    pub(crate) async fn inbox(&self, request: &Arc<Request>) -> laravel::Result<Inbox> {
        let user = match (&self.notifications, self.user_loader_for(request)) {
            (Some(_), Some(user)) => user(Arc::clone(request)).await?,
            _ => None,
        };
        user.and_then(|user| user.id)
            .map(|id| {
                let channel = crate::notification::broadcast::active_channel(self, &id);
                Inbox::of(crate::notification::inbox_key(self.panel_id(), &id)).on(channel)
            })
            .ok_or_else(|| laravel::abort(403))
    }

    /// Raises the size of the largest file the upload fields accept, in megabytes. The framework's limit of
    /// 16 MB applies without it; each field's own [`max_size`](crate::FileUpload::max_size) still applies.
    #[must_use]
    pub fn max_upload_size(mut self, megabytes: usize) -> Self {
        self.upload_megabytes = Some(megabytes);
        self
    }

    pub(crate) fn upload_megabytes(&self) -> Option<usize> {
        self.upload_megabytes
    }

    /// The panel's path, without a tenant.
    pub(crate) fn base(&self) -> &str {
        &self.path
    }

    pub(crate) fn zone_name(&self) -> Option<&str> {
        self.timezone.as_deref()
    }

    pub(crate) fn is_guest(&self) -> bool {
        self.guest
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub(crate) fn entry(&self, slug: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.slug() == slug)
    }

    pub(crate) fn tenancy(&self) -> Option<&Tenancy> {
        self.tenancy.as_ref()
    }

    /// Where every URL of the panel starts: its path, followed by the active tenant when it has tenants.
    /// Every URL the panel builds starts from here.
    pub(crate) fn prefix(&self) -> String {
        match (&self.tenancy, tenancy::active_slug()) {
            (Some(_), Some(slug)) if self.tenant_domain.is_none() => self.tenant_url(&slug),
            (Some(_), Some(_)) => format!("{}{}", tenancy::active_origin().unwrap_or_default(), self.path),
            _ => self.path.clone(),
        }
    }

    pub(crate) fn tenants_by_domain(&self) -> bool {
        self.tenancy.is_some() && self.tenant_domain.is_some()
    }

    pub(crate) fn tenant_origin(&self, request: &Request, tenant: &tenancy::Summary) -> String {
        let Some(pattern) = &self.tenant_domain else {
            return String::new();
        };
        let origin = request.origin();
        let (scheme, port) = tenancy::split_origin(&origin);
        let host = match &tenant.domain {
            Some(domain) => domain.clone(),
            None => match pattern.port().or(port) {
                Some(port) => format!("{}:{port}", pattern.host(&tenant.slug)),
                None => pattern.host(&tenant.slug),
            },
        };
        format!("{scheme}://{host}")
    }

    pub(crate) fn tenant_link(&self, request: &Request, tenant: &tenancy::Summary) -> String {
        if self.tenant_domain.is_none() {
            return self.tenant_url(&tenant.slug);
        }
        format!("{}{}", self.tenant_origin(request, tenant), self.path)
    }

    pub(crate) fn tenant_profile_link(&self, request: &Request, tenant: &tenancy::Summary) -> String {
        if self.tenant_domain.is_none() {
            return format!("{}/profile", self.tenant_url(&tenant.slug));
        }
        format!("{}{}/tenant-profile", self.tenant_origin(request, tenant), self.path)
    }

    pub(crate) fn tenant_url(&self, slug: &str) -> String {
        format!("{}/{}", self.path, tenancy::segment(slug))
    }

    pub(crate) fn registration_url(&self) -> String {
        format!("{}/new", self.path)
    }

    pub(crate) fn profile_url(&self) -> String {
        if self.tenant_domain.is_some() {
            format!("{}/tenant-profile", self.prefix())
        } else {
            format!("{}/profile", self.prefix())
        }
    }

    pub(crate) fn resource_url<R: Resource>(&self) -> String {
        format!("{}/{}", self.prefix(), R::slug())
    }

    pub(crate) fn dashboard_url(&self) -> String {
        let prefix = self.prefix();
        if prefix.is_empty() { "/".to_owned() } else { prefix }
    }

    /// Resolves the tenant of the route, makes it the active one for the request, and remembers it as the
    /// user's last. Without tenancy the request passes untouched.
    pub(crate) async fn enter(&self, tenant: Option<&str>, mut request: Request) -> laravel::Result<Request> {
        self.mark_current();
        let Some(tenancy) = &self.tenancy else {
            return Ok(request);
        };
        tenancy.remember_listing(&mut request);
        let current = self
            .find_tenant(tenancy, tenant, &request)
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        if let Ok(session) = request.session() {
            let key = self.session_key();
            if session.get::<String>(&key).as_deref() != Some(&current.summary.slug) {
                session.put(&key, &current.summary.slug);
            }
        }
        tenancy::enter(&mut request, current, self.tenant_tables().clone());
        Ok(request)
    }

    async fn find_tenant(
        &self,
        tenancy: &Tenancy,
        slug: Option<&str>,
        request: &Request,
    ) -> laravel::Result<Option<tenancy::CurrentTenant>> {
        if let Some(pattern) = &self.tenant_domain
            && let Some(current) = tenancy.resolve_host(request, pattern).await?
        {
            return Ok(Some(current));
        }
        match slug {
            Some(slug) => tenancy.resolve(request, slug).await,
            None => Ok(None),
        }
    }

    pub(crate) async fn on_tenant_host(&self, request: &Request) -> laravel::Result<bool> {
        match (&self.tenancy, &self.tenant_domain) {
            (Some(tenancy), Some(pattern)) => tenancy.is_tenant_host(request, pattern).await,
            _ => Ok(true),
        }
    }

    pub(crate) async fn enter_default(&self, mut request: Request) -> laravel::Result<Request> {
        self.mark_current();
        let Some(tenancy) = &self.tenancy else {
            return Ok(request);
        };
        if tenancy::active().is_some() {
            return Ok(request);
        }
        tenancy.remember_listing(&mut request);
        if let Some(current) = self.find_tenant(tenancy, None, &request).await? {
            tenancy::enter(&mut request, current, self.tenant_tables().clone());
            return Ok(request);
        }
        let tenants = tenancy.list(&request).await?;
        let last: Option<String> = request
            .session()
            .ok()
            .and_then(|session| session.get(&self.session_key()));
        let Some(pick) = tenants
            .iter()
            .find(|tenant| Some(&tenant.slug) == last.as_ref())
            .or_else(|| tenants.first())
        else {
            return Ok(request);
        };
        let Some(current) = tenancy.resolve(&request, &pick.slug).await? else {
            return Ok(request);
        };
        let origin = self
            .tenant_domain
            .is_some()
            .then(|| self.tenant_origin(&request, &current.summary));
        tenancy::enter_at(&mut request, current, self.tenant_tables().clone(), origin);
        Ok(request)
    }

    fn session_key(&self) -> String {
        format!("{}.{}", self.scoped("laravel_admin.tenant"), self.path)
    }

    /// The tables the panel's resources own, by what ties their rows to a tenant.
    pub(crate) fn tenant_tables(&self) -> &std::collections::HashMap<String, Ownership> {
        let Some(tenancy) = &self.tenancy else {
            unreachable!("only a panel with tenants has owned tables");
        };
        tenancy.tables(|resolver| {
            let mut tables = std::collections::HashMap::new();
            let mut seen = std::collections::HashSet::new();
            let mut declared = std::collections::HashSet::new();
            let mut offered: Vec<(String, String)> = Vec::new();
            let mut pending: std::collections::VecDeque<Arc<dyn ErasedResource>> = self
                .entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Resource(resource) => Some(Arc::clone(resource)),
                    Entry::Page(_) => None,
                })
                .collect();
            while let Some(resource) = pending.pop_front() {
                let (table, ownership) = resource.ownership(resolver);
                declared.insert(table.clone());
                if !seen.insert(resource.slug()) {
                    continue;
                }
                offered.extend(
                    resource
                        .relationship_tables()
                        .into_iter()
                        .map(|offered| (resource.label(), offered)),
                );
                if ownership != Ownership::Unscoped {
                    let mut owner = &ownership;
                    while let Ownership::Through { table, parent, .. } = owner {
                        tables.entry(table.clone()).or_insert_with(|| (**parent).clone());
                        owner = parent;
                    }
                    tables.entry(table).or_insert(ownership);
                }
                pending.extend(resource.related());
            }
            for (resource, table) in offered {
                assert!(
                    declared.contains(&table) || tables.contains_key(&table),
                    "a relationship field of the `{resource}` resource offers rows of `{table}`, which no resource of \
                     this tenant panel declares as tenant data or as shared: register a resource for it \
                     (with `Resource::scoped_to_tenant` returning false when every tenant shares it), or call \
                     `without_tenant_scope()` on the field"
                );
            }
            tables
        })
    }

    /// The bare panel path of a panel with tenants: sends the user to their last tenant, else the first, else
    /// to the registration page.
    pub(crate) async fn home(&self, request: Request) -> laravel::Result<laravel::prelude::Redirect> {
        use laravel::prelude::Redirect;
        let Some(tenancy) = &self.tenancy else {
            return Err(laravel::abort(404));
        };
        let tenants = tenancy.list(&request).await?;
        let last: Option<String> = request
            .session()
            .ok()
            .and_then(|session| session.get(&self.session_key()));
        let pick = tenants
            .iter()
            .find(|tenant| Some(&tenant.slug) == last.as_ref())
            .or_else(|| tenants.first());
        match pick {
            Some(tenant) => Ok(Redirect::to(self.tenant_link(&request, tenant))),
            None if tenancy.registration.is_some() => Ok(Redirect::to(self.registration_url())),
            None => Err(laravel::abort(403)),
        }
    }

    /// The `breadcrumbs` prop: the dashboard, `trail`, and the current page.
    pub(crate) fn breadcrumbs(&self, trail: Vec<Crumb>, current: &str) -> Value {
        breadcrumbs(&self.dashboard_url(), trail, current)
    }

    /// The crumb of the entry that `parent` names, for a page nested under it.
    pub(crate) fn parent_trail(&self, parent: Option<String>) -> Vec<Crumb> {
        parent
            .and_then(|parent| self.entry(&parent).map(|entry| (entry.nav().label, entry.slug())))
            .map(|(label, slug)| Crumb::new(label, Some(format!("{}/{slug}", self.prefix()))))
            .into_iter()
            .collect()
    }

    /// The shared `admin` prop. Badges, authorization and the user are checked for each full page load.
    pub(crate) async fn admin(&self, request: &Arc<Request>) -> laravel::Result<Value> {
        let dashboard = self.dashboard_url();
        let prefix = self.prefix();
        let tenantless = self.tenancy.is_some() && tenancy::active_slug().is_none();
        let mut candidates = vec![Candidate {
            id: None,
            label: "Dashboard".into(),
            url: dashboard.clone(),
            icon: Some("dashboard".into()),
            group: None,
            sort: i32::MIN,
            parent: None,
            badge: None,
            exact: true,
        }];
        let (entries, user) = task::try_join!(
            task::map(&self.entries, NAVIGATION_CONCURRENCY, |entry| {
                let prefix = prefix.as_str();
                async move {
                    if tenantless || !entry.visible_to(request).await? {
                        return Ok(None);
                    }
                    let meta = entry.nav();
                    Ok::<_, laravel::Error>(Some(Candidate {
                        url: format!("{prefix}/{}", meta.slug),
                        id: Some(meta.slug),
                        label: meta.label,
                        icon: meta.icon,
                        group: meta.group,
                        sort: meta.sort,
                        parent: meta.parent,
                        badge: entry.badge(request).await?,
                        exact: false,
                    }))
                }
            }),
            async {
                let user = match self.user_loader_for(request) {
                    Some(user) => user(Arc::clone(request)).await?,
                    None => None,
                };
                let user = user.map(|user| self.auth.decorate(user, &self.path));
                let notifications = match (&self.notifications, user.as_ref().and_then(|user| user.id.clone())) {
                    (Some(config), Some(id)) => Some(json!({
                        "url": format!("{prefix}/notifications"),
                        "unread": Inbox::of(crate::notification::inbox_key(self.panel_id(), &id)).unread().await?,
                        "pollInterval": config.polling.and_then(|interval| u64::try_from(interval.as_millis()).ok()),
                        "broadcast": crate::notification::broadcast::client(self, &id),
                    })),
                    _ => None,
                };
                Ok::<_, laravel::Error>((user, notifications))
            },
        )?;
        let (user, notifications) = user;
        let live = crate::live::shared(self, &entries, user.as_ref());
        let ai = crate::ai::prop(self, user.as_ref(), request).await?;
        candidates.extend(entries.into_iter().flatten());
        candidates.extend(self.links.iter().map(Candidate::link));
        let mut admin = json!({
            "id": self.panel_id(),
            "name": self.name,
            "path": dashboard,
            "extensions": self.extensions_prop(),
            "navigation": assemble(candidates, &self.groups, request.path()),
            "user": user,
            "notifications": notifications,
            "live": live,
            "uploadUrl": format!("{prefix}/{}", crate::uploads::ROUTE),
            "searchUrl": format!("{prefix}/-/search"),
            "ai": ai,
            "tenant": self.tenant_prop(request).await?,
            "timezone": self.timezone,
            "theme": self.theme_prop(),
        });
        if let (Some(admin), Some(locale)) = (admin.as_object_mut(), self.locale_prop().as_object()) {
            admin.extend(locale.clone());
        }
        crate::i18n::lang::localize(&mut admin);
        Ok(admin)
    }

    /// The shared `admin.tenant` prop: the current tenant, the ones the user may switch to, and the
    /// registration and profile pages. Null without tenancy.
    async fn tenant_prop(&self, request: &Request) -> laravel::Result<Value> {
        let Some(tenancy) = &self.tenancy else {
            return Ok(Value::Null);
        };
        let link = |tenant: &tenancy::Summary| {
            let mut value = serde_json::to_value(tenant).unwrap_or_default();
            value["url"] = self.tenant_link(request, tenant).into();
            value
        };
        let current = tenancy::summary(request);
        Ok(json!({
            "current": current.as_ref().map(link),
            "tenants": tenancy.list(request).await?.iter().map(link).collect::<Vec<_>>(),
            "registrationUrl": tenancy.registration.is_some().then(|| self.registration_url()),
            "profileUrl": (tenancy.profile.is_some() && current.is_some()).then(|| self.profile_url()),
        }))
    }

    pub(crate) fn has_dashboard_widgets(&self) -> bool {
        self.widgets.is_some() || !self.widget_slots.is_empty()
    }

    pub(crate) fn dashboard_filter_listing(&self) -> Vec<Value> {
        self.dashboard_filters
            .as_ref()
            .map(DashboardFilters::listing)
            .unwrap_or_default()
    }

    fn dashboard_scope(&self, request: &Request) -> WidgetScope {
        let values = self
            .dashboard_filters
            .as_ref()
            .map(|filters| filters.resolve(request).0)
            .unwrap_or_default();
        WidgetScope::default().with_filters(values)
    }

    pub(crate) async fn dashboard_widgets(&self, request: &Request) -> Vec<(String, Widget)> {
        let scope = self.dashboard_scope(request);
        let mut widgets: Vec<(String, Widget)> = match &self.widgets {
            Some(batch) => batch
                .load_in(request, scope.clone())
                .await
                .into_iter()
                .map(|widget| (widget.name.clone(), widget))
                .collect(),
            None => Vec::new(),
        };
        for lazy in &self.widget_slots {
            if lazy.is_visible(request).await {
                widgets.push((lazy.name().to_owned(), lazy.loaded(request, scope.clone()).await));
            }
        }
        widgets
    }

    pub(crate) async fn dashboard_widget(&self, request: &Request, name: &str) -> Result<Widget, Vec<String>> {
        let scope = self.dashboard_scope(request);
        let mut names = Vec::new();
        for lazy in &self.widget_slots {
            if !lazy.is_visible(request).await {
                continue;
            }
            if lazy.name() == name {
                return Ok(lazy.loaded(request, scope).await);
            }
            names.push(lazy.name().to_owned());
        }
        let batch = match &self.widgets {
            Some(batch) => batch.load_in(request, scope).await,
            None => Vec::new(),
        };
        let (found, others): (Vec<_>, Vec<_>) = batch.into_iter().partition(|widget| widget.name == name);
        found
            .into_iter()
            .next()
            .ok_or_else(|| others.into_iter().map(|widget| widget.name).chain(names).collect())
    }

    pub(crate) async fn dashboard(&self, request: &Arc<Request>) -> laravel::Result<Page> {
        let entries = self.entries.clone();
        let base = self.prefix();
        let resources_request = Arc::clone(request);
        let mut extra = Props::new();
        extra.insert(
            "resources",
            inertia::try_lazy(async move || {
                let resources: Vec<_> = entries
                    .iter()
                    .filter_map(|entry| match entry {
                        Entry::Resource(resource) => Some(resource),
                        _ => None,
                    })
                    .collect();
                let counted = task::map(resources, NAVIGATION_CONCURRENCY, |resource| async {
                    if !resource.visible(&resources_request).await? {
                        return Ok(None);
                    }
                    Ok::<_, laravel::Error>(Some(json!({
                        "label": crate::i18n::lang::resource_plural(resource.slug(), resource.plural_label()),
                        "url": format!("{base}/{}", resource.slug()),
                        "count": resource.count().await?,
                    })))
                })
                .await?;
                Ok::<_, laravel::Error>(counted.into_iter().flatten().collect::<Vec<_>>())
            }),
        );
        let (values, filter_bar) = match &self.dashboard_filters {
            Some(filters) => filters.resolve(request),
            None => (Default::default(), json!([])),
        };
        let scope = WidgetScope::default().with_filters(values);
        let mut slots = Vec::new();
        if let Some(widgets) = &self.widgets {
            extra.insert("widgets", widgets.defer_in(request, scope.clone()));
            slots.push((0, json!({ "prop": "widgets", "name": "widgets", "columnSpan": null })));
        }
        for widget in &self.widget_slots {
            if widget.is_visible(request).await {
                extra.insert(widget.prop(), widget.defer(request, scope.clone()));
                slots.push((widget.sort_key(), widget.slot()));
            }
        }
        slots.sort_by_key(|(sort, _)| *sort);
        let props = json!({
            "title": "Dashboard",
            "breadcrumbs": [{ "label": "Dashboard", "url": null }],
            "widgetSlots": slots.into_iter().map(|(_, slot)| slot).collect::<Vec<_>>(),
            "dashboardFilters": filter_bar,
        });
        render_with(self, request, "admin/Dashboard", props, extra).await
    }
}
