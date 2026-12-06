use app::http::middleware::HandleInertiaRequests;
use app::models::User;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::AdminServiceProvider;

laravel::db::migrations!(fn migrations = "database/migrations");

fn create() -> Application {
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
            providers.add(AdminServiceProvider::new(|panel| panel.name("Guarded")));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

#[laravel::test(app = create)]
async fn a_panel_rejects_guests_by_default(app: Application) {
    app.get("/admin").await.assert_unauthorized();
}

#[laravel::test(app = create)]
async fn a_panel_admits_authenticated_users(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("admin.name", "Guarded");

    Ok(())
}
