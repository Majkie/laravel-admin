#![allow(dead_code)]

use app::admin::{AuthorResource, CountryResource, PostResource, TagResource};
use app::http::middleware::HandleInertiaRequests;
use app::models::User;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, AdminUser, Panel};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn user_loader(panel: Panel) -> Panel {
    panel.guest().user(|request| async move {
        let user: Option<User> = request.user().await?;
        Ok(user.map(|user| AdminUser::new(user.name).email(user.email).id(user.id)))
    })
}

pub fn admin(panel: Panel) -> Panel {
    user_loader(panel)
        .name("Admin")
        .access_tokens()
        .activity_log()
        .saved_views()
        .mcp_user::<User>()
        .database_notifications_broadcast()
        .resource::<PostResource>()
        .resource::<TagResource>()
        .resource::<AuthorResource>()
}

pub fn app_panel(panel: Panel) -> Panel {
    user_loader(panel)
        .id("app")
        .path("/app")
        .name("Portal")
        .access_tokens()
        .activity_log()
        .saved_views()
        .mcp_user::<User>()
        .database_notifications_broadcast()
        .resource::<PostResource>()
        .resource::<TagResource>()
        .resource::<CountryResource>()
}

pub fn builder() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_APP_ID", "test-app"),
            ("REVERB_APP_KEY", "test-key"),
            ("REVERB_APP_SECRET", "test-secret"),
            ("REVERB_HOST", "localhost"),
            ("REVERB_PORT", "8080"),
            ("REVERB_SCHEME", "http"),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn chained() -> Application {
    builder()
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(admin).panel(app_panel));
        })
        .create()
}

pub fn exporting() -> Application {
    builder()
        .with_providers(|providers| {
            providers.add(
                AdminServiceProvider::new(|panel| user_loader(panel).resource::<AuthorResource>())
                    .panel(|panel| user_loader(panel).id("app").path("/app").resource::<AuthorResource>()),
            );
        })
        .create()
}

pub fn separate() -> Application {
    builder()
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(admin));
            providers.add(AdminServiceProvider::new(app_panel));
        })
        .create()
}
