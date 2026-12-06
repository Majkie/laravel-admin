use std::time::Duration;

use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use laravel_admin::{AdminServiceProvider, AdminUser, Color, Panel};

use crate::admin::{
    AuthorResource, BillingSettings, CityResource, CountryResource, PostResource, ProductResource, Reports, Settings,
    TagResource, TeamResource, TrafficReport, filters as dashboard_filters, lazy_widgets, widgets,
};
use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::{Team, User, signed_in};
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    configure_panel(true, true, true)
}

pub fn configure_multi() -> ApplicationBuilder {
    configure_panel(false, false, true)
}

/// The application, with or without teams on the panel. The test suite's panel has none, so its tests
/// keep their `/admin/...` URLs; the tenancy tests build the panel with them.
pub fn configure_with(tenancy: bool) -> ApplicationBuilder {
    configure_panel(tenancy, false, false)
}

fn configure_panel(tenancy: bool, login: bool, portal: bool) -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            let provider = AdminServiceProvider::new(move |panel: Panel| {
                let panel = if tenancy {
                    panel
                        .tenant::<Team>()
                        .tenant_registration::<TeamResource>()
                        .tenant_profile::<TeamResource>()
                } else {
                    panel
                };
                let panel = panel
                    .path("/admin")
                    .name("Playground Admin")
                    .locales(["en", "cs", "ar"])
                    .colors(|colors| colors.primary(Color::Indigo))
                    .navigation_groups(["Content", "People", "Insights", "Settings"]);
                let panel = if login {
                    panel.login::<User>().password_reset().profile()
                } else {
                    panel.guest().user(|request| async move {
                        let user = signed_in(&request).await?;
                        Ok(user.map(|user| AdminUser::new(user.name).email(user.email).id(user.id)))
                    })
                };
                let panel = lazy_widgets().into_iter().fold(panel, Panel::widget);
                panel
                    .database_notifications_polling(Duration::from_secs(30))
                    .database_notifications_broadcast()
                    .live()
                    .saved_views()
                    .access_tokens()
                    .activity_log()
                    .mcp_user::<User>()
                    .ai_with(|ai| {
                        ai.suggestions([
                            "Show me the latest posts",
                            "Which posts are still drafts?",
                            "How many authors do we have?",
                        ])
                    })
                    .dashboard_filters(dashboard_filters)
                    .scoped_widgets(widgets)
                    .resource::<PostResource>()
                    .resource::<AuthorResource>()
                    .resource::<TagResource>()
                    .resource::<CountryResource>()
                    .resource::<CityResource>()
                    .resource::<ProductResource>()
                    .page::<Reports>()
                    .page::<TrafficReport>()
                    .form_page::<Settings>()
                    .page::<BillingSettings>()
            });
            providers.add(if portal {
                provider.panel(crate::admin::portal)
            } else {
                provider
            });
        })
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
