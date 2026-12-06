mod tenancy_support;

use app::models::{Post, Team};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;
use tenancy_support::{domain_app, world};

#[laravel::test(app = domain_app)]
async fn the_subdomain_picks_the_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("http://acme.example.com/admin")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("admin.tenant.current.slug", "acme")
        .equals("admin.tenant.current.name", "Acme");
    app.get("http://initech.example.com/admin")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("admin.tenant.current.slug", "initech");

    app.get("http://globex.example.com/admin")
        .acting_as(&world.alice)
        .await
        .assert_not_found();
    app.get("http://nope.example.com/admin/posts")
        .acting_as(&world.alice)
        .await
        .assert_not_found();
    app.get("http://acme.example.com/admin/acme/posts")
        .acting_as(&world.alice)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = domain_app)]
async fn the_central_host_sends_the_user_to_a_tenants_address(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("http://example.com/admin")
        .acting_as(&world.alice)
        .await
        .assert_redirect_to("http://acme.example.com/admin");
    app.get("http://example.com/admin")
        .acting_as(&world.bob)
        .await
        .assert_redirect_to("http://globex.example.com/admin");
    app.get("http://example.com/admin/posts")
        .acting_as(&world.alice)
        .await
        .assert_not_found();

    let nobody = app::models::User::factory().create().await?;
    app.get("http://example.com/admin")
        .acting_as(&nobody)
        .await
        .assert_redirect_to("/admin/new");

    Ok(())
}

#[laravel::test(app = domain_app)]
async fn urls_stay_on_the_tenants_host_and_the_switcher_links_to_the_others(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("http://acme.example.com/admin")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("admin.path", "/admin")
        .equals("admin.navigation.0.items.0.url", "/admin")
        .equals("admin.navigation.1.items.0.url", "/admin/posts")
        .equals("admin.uploadUrl", "/admin/-/uploads")
        .equals("admin.searchUrl", "/admin/-/search")
        .equals("admin.notifications.url", "/admin/notifications")
        .equals("admin.tenant.current.url", "http://acme.example.com/admin")
        .equals("admin.tenant.tenants.1.url", "http://initech.example.com/admin")
        .equals("admin.tenant.registrationUrl", "/admin/new")
        .equals("admin.tenant.profileUrl", "/admin/tenant-profile")
        .equals("resources.0.url", "/admin/posts");

    let post = world.acme_post.id;
    app.get("http://acme.example.com/admin/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("resource.indexUrl", "/admin/posts")
        .equals("resource.createUrl", "/admin/posts/create")
        .equals("table.actionsUrl", "/admin/posts/actions")
        .equals(
            "breadcrumbs",
            json!([{ "label": "Dashboard", "url": "/admin" }, { "label": "Posts", "url": null }]),
        );
    app.get(format!("http://acme.example.com/admin/posts/{post}/edit"))
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals(
            "action",
            json!({ "url": format!("/admin/posts/{post}"), "method": "put" }),
        );

    Ok(())
}

#[laravel::test(app = domain_app)]
async fn every_endpoint_serves_only_its_hosts_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let post = world.globex_post.id;

    app.get("http://acme.example.com/admin/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("table.rows.total", 1);
    app.get("http://globex.example.com/admin/posts")
        .acting_as(&world.bob)
        .await
        .assert_inertia()
        .equals("table.rows.total", 1);

    for url in [
        format!("http://acme.example.com/admin/posts/{post}/edit"),
        format!("http://acme.example.com/admin/posts/{post}"),
        format!("http://acme.example.com/admin/authors/{}/edit", world.globex_author.id),
    ] {
        app.get(&url).acting_as(&world.alice).await.assert_not_found();
    }
    app.put(format!("http://acme.example.com/admin/posts/{post}"))
        .acting_as(&world.alice)
        .form([("title", "Hijacked"), ("status", "draft")])
        .await
        .assert_not_found();
    app.delete(format!("http://acme.example.com/admin/posts/{post}"))
        .acting_as(&world.alice)
        .await
        .assert_not_found();
    app.assert_database_has("posts", json!({ "id": post, "title": "Globex post" }))
        .await;

    for url in [
        "http://acme.example.com/admin/notifications",
        "http://acme.example.com/admin/-/search?q=post",
        "http://acme.example.com/admin/activity",
        "http://acme.example.com/admin/access-tokens",
        "http://acme.example.com/admin/posts/options/author_id",
    ] {
        app.get(url).acting_as(&world.alice).await.assert_ok();
    }
    for url in [
        "http://globex.example.com/admin/notifications",
        "http://globex.example.com/admin/-/search?q=post",
        "http://globex.example.com/admin/posts/options/author_id",
        "http://globex.example.com/admin/profile",
    ] {
        app.get(url).acting_as(&world.alice).await.assert_not_found();
    }

    let options = app
        .get("http://acme.example.com/admin/posts/options/author_id")
        .acting_as(&world.alice)
        .await;
    let labels: Vec<_> = options.json()["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["label"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(labels, ["Acme Ann"]);

    Ok(())
}

#[laravel::test(app = domain_app)]
async fn saving_redirects_stay_on_the_host(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("http://acme.example.com/admin/posts")
        .acting_as(&world.alice)
        .form([("title", "New one"), ("status", "draft")])
        .await
        .assert_redirect_to("/admin/posts");
    let created = Post::query()
        .filter(Post::title.eq("New one"))
        .first()
        .await?
        .expect("the post was created");
    assert_eq!(created.team_id, Some(world.acme.id));

    Ok(())
}

#[laravel::test(app = domain_app)]
async fn the_tenant_settings_page_has_its_own_path(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("http://acme.example.com/admin/tenant-profile")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("action", json!({ "url": "/admin/tenant-profile", "method": "put" }))
        .equals("values", json!({ "name": "Acme", "slug": "acme" }));

    app.put("http://acme.example.com/admin/tenant-profile")
        .acting_as(&world.alice)
        .json(json!({ "name": "Acme Inc", "slug": "acme-inc" }))
        .await
        .assert_redirect_to("http://acme-inc.example.com/admin/tenant-profile");
    app.assert_database_has("teams", json!({ "id": world.acme.id, "slug": "acme-inc" }))
        .await;

    Ok(())
}

#[laravel::test(app = domain_app)]
async fn registering_a_tenant_lands_on_its_subdomain(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("http://example.com/admin/new")
        .acting_as(&world.bob)
        .json(json!({ "name": "Hooli", "slug": "hooli" }))
        .await
        .assert_redirect_to("http://hooli.example.com/admin");
    app.get("http://hooli.example.com/admin")
        .acting_as(&world.bob)
        .await
        .assert_ok();
    app.get("http://hooli.example.com/admin")
        .acting_as(&world.alice)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = domain_app)]
async fn a_custom_domain_is_a_tenant_too(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let custom = create!(Team {
        name: "Custom",
        slug: "custom",
        domain: "app.custom.test"
    })
    .await?;
    custom.users().attach(&world.alice).await?;

    app.get("http://app.custom.test/admin")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("admin.tenant.current.slug", "custom")
        .equals("admin.tenant.current.url", "http://app.custom.test/admin")
        .equals("admin.navigation.1.items.0.url", "/admin/posts");
    app.get("http://app.custom.test/admin")
        .acting_as(&world.bob)
        .await
        .assert_not_found();
    app.get("http://other.custom.test/admin/posts")
        .acting_as(&world.alice)
        .await
        .assert_not_found();

    let page = app.get("http://acme.example.com/admin").acting_as(&world.alice).await;
    let page = page.assert_inertia();
    let page = page.equals("admin.tenant.tenants.1.slug", "custom");
    page.equals("admin.tenant.tenants.1.url", "http://app.custom.test/admin");

    create!(Post {
        title: "Custom post",
        team_id: custom.id
    })
    .await?;
    app.get("http://app.custom.test/admin/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("table.rows.total", 1);

    Ok(())
}

#[laravel::test(app = domain_app)]
async fn the_mcp_endpoint_has_no_tenant_segment(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("http://acme.example.com/admin/mcp")
        .acting_as(&world.alice)
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        .await
        .assert_unauthorized();
    app.post("http://acme.example.com/admin/acme/mcp")
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        .await
        .assert_not_found();
    let _ = Team::query().count().await?;

    Ok(())
}
