use app::http::middleware::HandleInertiaRequests;
use app::models::User;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, Page};

laravel::db::migrations!(fn migrations = "database/migrations");

struct Billing;

impl Page for Billing {
    fn slug() -> String {
        "settings/billing".into()
    }

    fn title() -> String {
        "Billing".into()
    }
}

struct ReportsSummary;

impl Page for ReportsSummary {
    fn slug() -> String {
        "reports-summary".into()
    }

    fn title() -> String {
        "Summary".into()
    }
}

struct Named;

impl Page for Named {
    fn slug() -> String {
        "named".into()
    }

    fn title() -> String {
        "Named".into()
    }

    fn component() -> String {
        "admin/Elsewhere".into()
    }
}

fn create_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| {
                panel.guest().page::<Billing>().page::<ReportsSummary>().page::<Named>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

#[laravel::test(app = create_app)]
async fn a_plain_page_renders_the_component_named_after_its_slug(app: Application) {
    let component = |path: &'static str| {
        let app = &app;
        async move { app.get(path).await.assert_inertia().page().component.clone() }
    };
    assert_eq!(component("/admin/settings/billing").await, "admin/settings/Billing");
    assert_eq!(component("/admin/reports-summary").await, "admin/ReportsSummary");
    assert_eq!(component("/admin/named").await, "admin/Elsewhere");
}
