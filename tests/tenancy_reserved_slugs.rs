mod tenancy_support;

use app::models::Team;
use laravel::testing::prelude::*;
use laravel_admin::tenancy::{RESERVED_SLUGS, is_reserved_slug};
use serde_json::json;
use tenancy_support::{domain_app, path_app, world};

#[test]
fn the_reserved_list_covers_the_panels_own_segments() {
    for slug in ["new", "login", "profile", "-", "mcp", "NEW"] {
        assert!(is_reserved_slug(slug), "{slug}");
    }
    assert!(!is_reserved_slug("acme"));
    assert!(RESERVED_SLUGS.contains(&"tenant-profile"));
}

#[laravel::test(app = path_app)]
async fn registration_rejects_a_reserved_slug(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    for slug in ["new", "login", "mcp", "-"] {
        app.post("/admin/new")
            .acting_as(&world.bob)
            .json(json!({ "name": "Hooli", "slug": slug }))
            .await
            .assert_unprocessable();
    }
    assert_eq!(Team::query().count().await?, 3);

    app.post("/admin/new")
        .acting_as(&world.bob)
        .json(json!({ "name": "Hooli", "slug": "hooli" }))
        .await
        .assert_redirect_to("/admin/hooli");
    Ok(())
}

#[laravel::test(app = path_app)]
async fn the_profile_cannot_take_a_reserved_slug(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    app.put("/admin/acme/profile")
        .acting_as(&world.alice)
        .json(json!({ "name": "Acme", "slug": "login" }))
        .await
        .assert_unprocessable();
    assert_eq!(Team::find_or_fail(world.acme.id).await?.slug, "acme");
    Ok(())
}

#[laravel::test(app = domain_app)]
async fn subdomain_tenants_may_use_any_slug(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    app.post("http://example.com/admin/new")
        .acting_as(&world.bob)
        .json(json!({ "name": "Login Inc", "slug": "login" }))
        .await
        .assert_redirect();
    Ok(())
}
