mod tenancy_support;

use app::admin::TeamResource;
use app::models::{Team, User};
use laravel::testing::prelude::*;
use serde_json::json;
use tenancy_support::{build_with_login, world};

fn login_app() -> Application {
    build_with_login(|panel| {
        panel
            .tenant::<Team>()
            .tenant_registration::<TeamResource>()
            .tenant_profile::<TeamResource>()
    })
}

fn login_domain_app() -> Application {
    build_with_login(|panel| {
        panel
            .tenant::<Team>()
            .tenant_domain("{tenant}.example.com")
            .tenant_registration::<TeamResource>()
    })
}

#[laravel::test(app = login_app)]
async fn the_account_profile_renders_the_shell_of_the_default_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("/admin/profile")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("admin.tenant.current.slug", "acme")
        .equals("admin.navigation.0.items.0.url", "/admin/acme")
        .equals("admin.navigation.1.items.0.url", "/admin/acme/posts")
        .equals("admin.tenant.tenants.1.slug", "initech")
        .equals("breadcrumbs.0.url", "/admin/acme")
        .equals("profile.action", json!({ "url": "/admin/profile", "method": "put" }));

    Ok(())
}

#[laravel::test(app = login_app)]
async fn the_profile_follows_the_last_tenant_the_user_visited(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let visit = app.get("/admin/initech").acting_as(&world.alice).await;
    visit.assert_ok();
    app.get("/admin/profile")
        .acting_as(&world.alice)
        .with_cookies_from(&visit)
        .await
        .assert_inertia()
        .equals("admin.tenant.current.slug", "initech")
        .equals("admin.navigation.1.items.0.url", "/admin/initech/posts");

    Ok(())
}

#[laravel::test(app = login_app)]
async fn the_profile_of_a_user_without_tenants_has_no_navigation(app: Application) -> laravel::Result<()> {
    let nobody = User::factory().create().await?;

    app.get("/admin/profile")
        .acting_as(&nobody)
        .await
        .assert_inertia()
        .equals("admin.tenant.current", serde_json::Value::Null)
        .missing("admin.navigation.1");

    Ok(())
}

#[laravel::test(app = login_domain_app)]
async fn on_a_domain_panel_the_profile_links_into_the_tenants_host(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("http://acme.example.com/admin/profile")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("admin.tenant.current.slug", "acme")
        .equals("admin.navigation.1.items.0.url", "/admin/posts");

    app.get("http://example.com/admin/profile")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("admin.tenant.current.slug", "acme")
        .equals("admin.navigation.1.items.0.url", "http://acme.example.com/admin/posts")
        .equals("breadcrumbs.0.url", "http://acme.example.com/admin");

    Ok(())
}
