mod tenancy_support;

use laravel::testing::prelude::*;
use laravel_admin::TenantQueryAudit;
use serde_json::{Value, json};
use tenancy_support::{path_app, world};

fn denied(response: &laravel::testing::TestResponse) -> bool {
    [403, 404, 422].contains(&response.status().as_u16())
}

#[laravel::test(app = path_app)]
async fn another_tenants_ids_are_refused_by_every_endpoint_class(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let (post, author, tag) = (world.globex_post.id, world.globex_author.id, world.globex_tag.id);
    let from = "/admin/acme/posts";

    let requests: Vec<(&str, String, Option<Value>)> = vec![
        ("get", format!("/admin/acme/posts/{post}"), None),
        ("get", format!("/admin/acme/posts/{post}/edit"), None),
        (
            "put",
            format!("/admin/acme/posts/{post}"),
            Some(json!({ "title": "x", "status": "draft" })),
        ),
        ("delete", format!("/admin/acme/posts/{post}"), None),
        (
            "post",
            format!("/admin/acme/posts/{post}/form-state"),
            Some(json!({ "values": {}, "changed": [] })),
        ),
        (
            "post",
            "/admin/acme/posts/actions/column:featured".into(),
            Some(json!({ "key": post.to_string(), "value": true })),
        ),
        (
            "post",
            "/admin/acme/posts/actions/publish".into(),
            Some(json!({ "keys": [post] })),
        ),
        (
            "post",
            "/admin/acme/posts/actions/reorder".into(),
            Some(json!({ "keys": [post] })),
        ),
        ("get", format!("/admin/acme/authors/{author}/edit"), None),
        (
            "put",
            format!("/admin/acme/authors/{author}"),
            Some(json!({ "name": "x", "email": "x@x.test" })),
        ),
        ("delete", format!("/admin/acme/authors/{author}"), None),
        ("get", format!("/admin/acme/authors/{author}/posts"), None),
        (
            "post",
            format!("/admin/acme/authors/{author}/posts/actions/publish"),
            Some(json!({ "keys": [post] })),
        ),
        ("get", format!("/admin/acme/tags/{tag}/edit"), None),
        ("put", format!("/admin/acme/tags/{tag}"), Some(json!({ "name": "x" }))),
        ("delete", format!("/admin/acme/tags/{tag}"), None),
        (
            "post",
            "/admin/acme/tags/actions/column:name".into(),
            Some(json!({ "key": tag.to_string(), "value": "x" })),
        ),
        ("get", "/admin/globex/posts".into(), None),
        ("get", "/admin/globex/-/search?q=post".into(), None),
        ("get", "/admin/globex/posts/options/author_id".into(), None),
        ("get", "/admin/globex/activity".into(), None),
        ("get", "/admin/globex/access-tokens".into(), None),
        ("get", "/admin/globex/notifications".into(), None),
        (
            "post",
            "/admin/globex/posts".into(),
            Some(json!({ "title": "x", "status": "draft" })),
        ),
    ];
    for (method, url, body) in requests {
        let mut request = match method {
            "get" => app.get(&url),
            "put" => app.put(&url),
            "delete" => app.delete(&url),
            _ => app.post(&url),
        }
        .acting_as(&world.alice)
        .from(from);
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request.await;
        assert!(denied(&response), "{method} {url} answered {}", response.status());
    }

    app.assert_database_has(
        "posts",
        json!({ "id": post, "title": "Globex post", "status": "draft" }),
    )
    .await;
    app.assert_database_has("authors", json!({ "id": author, "name": "Globex Gus" }))
        .await;
    app.assert_database_has("tags", json!({ "id": tag, "name": "globex-tag" }))
        .await;
    app.assert_database_count("posts", 2).await;

    Ok(())
}

#[laravel::test(app = path_app)]
async fn no_panel_query_touches_an_owned_table_without_the_tenant_filter(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    TenantQueryAudit::start();

    let alice = &world.alice;
    for url in [
        "/admin/acme",
        "/admin/acme/posts",
        "/admin/acme/posts?search=post&sort=title",
        "/admin/acme/posts/create",
        "/admin/acme/authors",
        "/admin/acme/tags",
        "/admin/acme/countries",
        "/admin/acme/-/search?q=acme",
        "/admin/acme/notifications",
        "/admin/acme/activity",
        "/admin/acme/access-tokens",
    ] {
        app.get(url).acting_as(alice).await.assert_ok();
    }
    app.get(format!("/admin/acme/posts/{}/edit", world.acme_post.id))
        .acting_as(alice)
        .await
        .assert_ok();
    app.get("/admin/acme/posts/options/author_id")
        .acting_as(alice)
        .await
        .assert_ok();
    app.post("/admin/acme/posts")
        .acting_as(alice)
        .form([("title", "Fresh"), ("status", "draft")])
        .await
        .assert_redirect();
    app.put(format!("/admin/acme/posts/{}", world.acme_post.id))
        .acting_as(alice)
        .form([("title", "Renamed"), ("status", "draft")])
        .await
        .assert_redirect();
    app.post("/admin/acme/tags/actions/column:name")
        .acting_as(alice)
        .json(json!({ "key": world.acme_tag.id.to_string(), "value": "inline" }))
        .await
        .assert_redirect();
    app.post("/admin/acme/posts/actions/delete_bulk")
        .acting_as(alice)
        .from("/admin/acme/posts")
        .json(json!({ "keys": [world.acme_post.id] }))
        .await
        .assert_redirect_back();

    TenantQueryAudit::assert_clean();

    Ok(())
}
