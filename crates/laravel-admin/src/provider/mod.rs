use std::sync::{Arc, Mutex};

use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::panel::Panel;
use crate::panel::registry::Panels;
use crate::provider::routes::web_routes;
use crate::uploads;

mod routes;

laravel::db::migrations!(fn migrations = "database/migrations");

/// The URL segments a resource owns, which a custom page cannot reuse.
const RESERVED: [&str; 4] = ["create", "actions", "options", "filter-options"];

type Configure = Box<dyn Fn(Panel) -> Panel + Send + Sync>;

/// Registers one or more [`Panel`]s and their routes in the `web` group.
///
/// Add several panels with [`panel`](Self::panel), or add several providers. Give each panel its own
/// [`id`](Panel::id) and [`path`](Panel::path) or [`domain`](Panel::domain): sessions, access tokens,
/// uploads, notifications and broadcast channels belong to one panel and are rejected by the others.
pub struct AdminServiceProvider {
    configures: Vec<Configure>,
    built: Mutex<Vec<Arc<Panel>>>,
    ai_env: Mutex<Option<Arc<laravel::config::Env>>>,
}

impl AdminServiceProvider {
    /// Builds the panel from the defaults (`/admin`, id `admin`, authenticated) with `configure`.
    ///
    /// # Panics
    ///
    /// Panics while the application boots when two routes of the panel would be the same URL, such as
    /// a custom resource page named like a nested resource, or when two panels share an id or a location.
    pub fn new(configure: impl Fn(Panel) -> Panel + Send + Sync + 'static) -> Self {
        Self {
            configures: vec![Box::new(configure)],
            built: Mutex::new(Vec::new()),
            ai_env: Mutex::new(None),
        }
    }

    /// Serves one more panel from the same provider.
    ///
    /// ```ignore
    /// AdminServiceProvider::new(|panel| panel.path("/admin").resource::<PostResource>())
    ///     .panel(|panel| panel.id("app").path("/app").resource::<TaskResource>())
    /// ```
    #[must_use]
    pub fn panel(mut self, configure: impl Fn(Panel) -> Panel + Send + Sync + 'static) -> Self {
        self.configures.push(Box::new(configure));
        self
    }
}

fn add_migrations(app: &mut Registrar) {
    let ours = migrations();
    let mut probe = app.migrations().clone();
    probe.add(ours.clone());
    if probe.validate().is_ok() {
        app.migrations().add(ours);
    }
}

impl ServiceProvider for AdminServiceProvider {
    fn config(&self, _: &mut laravel::config::Config, env: &laravel::config::Env) {
        *self.ai_env.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some(Arc::new(crate::ai::snapshot(env)));
    }

    fn register(&self, app: &mut Registrar) {
        let ai_env = self
            .ai_env
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let panels: Vec<Arc<Panel>> = self
            .configures
            .iter()
            .map(|configure| {
                let mut panel = configure(Panel::default());
                if let Some(env) = &ai_env {
                    panel.ai.use_env(Arc::clone(env));
                }
                Arc::new(panel)
            })
            .collect();
        let local = Panels::default();
        for panel in &panels {
            local.add(Arc::clone(panel));
        }
        *self.built.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = panels.clone();
        app.instance(Panels::default());
        app.discover(env!("CARGO_CRATE_NAME"));
        app.schedule().call(uploads::prune).hourly();
        if panels.iter().any(|panel| {
            panel.has_database_notifications()
                || panel.has_mcp()
                || panel.has_ai()
                || panel.has_access_tokens()
                || panel.has_activity_log()
                || panel.has_saved_views()
                || panel.uses_imports()
        }) {
            add_migrations(app);
        }
        for panel in panels {
            register_panel(app, panel);
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        warn_about_stale_frontend();
        let registry = app.resolve::<Panels>().await?;
        let built = self
            .built
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        for panel in &built {
            registry.add(Arc::clone(panel));
        }
        for panel in &built {
            panel.boot_plugins(app).await?;
        }
        Ok(())
    }
}

/// The published frontend packages talk to this crate through unversioned props, so the two must match.
fn warn_about_stale_frontend() {
    let crate_version = env!("CARGO_PKG_VERSION");
    if let Some(published) = crate::console::published_version(std::path::Path::new("."))
        && published != crate_version
    {
        tracing::warn!(
            "the admin frontend packages are version {published} but the laravel-admin crate is {crate_version}: \
             run `laravel admin:publish`"
        );
    }
}

fn register_panel(app: &mut Registrar, panel: Arc<Panel>) {
    panel.validate_auth();
    panel.install_languages();
    let guest = panel.is_guest();
    let domain = panel.host_pattern().map(str::to_owned);
    panel.ai.warn_when_unavailable();
    if panel.has_mcp() {
        let panel = Arc::clone(&panel);
        panel.mcp.register(app);
        let domain = domain.clone();
        app.routing().routes(move |route| {
            let panel = Arc::clone(&panel);
            match &domain {
                Some(domain) => route.domain(domain).group(|route| panel.mcp.routes(route, &panel)),
                None => panel.mcp.routes(route, &panel),
            }
        });
    }
    app.routing().web(move |route| match &domain {
        Some(domain) => route.domain(domain).group(|route| web_routes(route, &panel, guest)),
        None => web_routes(route, &panel, guest),
    });
}
