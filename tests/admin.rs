use app::models::Post;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

// Admin components live in the npm package, so the page-file check of `component()` is skipped.
fn assert_component(response: &TestResponse, expected: &str) {
    assert_eq!(response.assert_inertia().page().component, expected);
}

#[laravel::test]
async fn the_dashboard_lists_resources_and_navigation(app: Application) -> laravel::Result<()> {
    Post::factory().count(3).create().await?;

    let response = app.get("/admin").await;
    response.assert_ok();
    assert_component(&response, "admin/Dashboard");
    response
        .assert_inertia()
        .equals("title", "Dashboard")
        .equals("admin.name", "Playground Admin")
        .equals("breadcrumbs", json!([{ "label": "Dashboard", "url": null }]))
        .equals(
            "admin.navigation.0",
            json!({
                "label": null,
                "items": [
                    { "label": "Dashboard", "url": "/admin", "active": true, "icon": "dashboard", "badge": null },
                    { "label": "Products", "url": "/admin/products", "active": false, "icon": null, "badge": null },
                ],
            }),
        )
        .equals("admin.navigation.1.label", "Content")
        .equals(
            "admin.navigation.1.items.0",
            json!({ "label": "Posts", "url": "/admin/posts", "active": false, "icon": "file", "badge": "3" }),
        )
        .equals("admin.navigation.1.items.1.label", "Tags")
        .equals("admin.navigation.2.label", "People")
        .equals("admin.navigation.2.items.0.label", "Authors")
        .equals("admin.navigation.3.label", "Insights")
        .equals("admin.navigation.4.label", "Settings")
        .equals("resources.0.label", "Posts")
        .equals("resources.0.count", 3);

    Ok(())
}

#[laravel::test]
async fn the_index_serves_a_table_with_pagination(app: Application) -> laravel::Result<()> {
    Post::factory().count(20).create().await?;

    let response = app.get("/admin/posts").await;
    assert_component(&response, "admin/resources/Index");
    response
        .assert_inertia()
        .equals("resource.slug", "posts")
        .equals("resource.label", "Post")
        .equals("resource.pluralLabel", "Posts")
        .equals("resource.createUrl", "/admin/posts/create")
        .missing("rows")
        .equals(
            "table.columns.0",
            json!({ "type": "text", "name": "id", "label": "ID", "sortable": true, "props": {} }),
        )
        .equals("table.searchable", true)
        .equals("table.sort", json!({ "column": "created_at", "direction": "desc" }))
        .equals(
            "table.params",
            json!({ "search": "search", "sort": "sort", "filters": "filters", "page": "page", "cursor": "cursor", "group": "group", "view": "view" }),
        )
        .has_count("table.rows.data", 15)
        .equals("table.rows.total", 20)
        .equals("admin.navigation.1.items.0.active", true)
        .equals(
            "breadcrumbs",
            json!([{ "label": "Dashboard", "url": "/admin" }, { "label": "Posts", "url": null }]),
        )
        .missing("subNavigation")
        .scope("table.rows.data.0", |row| {
            row.has("key")
                .has("actions")
                .has("bulkActions")
                .has("url")
                // The featured toggle of a draft post is disabled.
                .equals("meta", json!({ "featured": { "disabled": true } }))
                .has("values.id")
                .has("values.title")
                .has("values.created_at")
                .missing("values.body")
        });

    app.get("/admin/posts?page=2")
        .await
        .assert_inertia()
        .has_count("table.rows.data", 5)
        .equals("table.rows.current_page", 2);

    Ok(())
}

#[laravel::test]
async fn the_create_page_renders_the_form(app: Application) {
    let response = app.get("/admin/posts/create").await;
    assert_component(&response, "admin/resources/Create");
    response
        .assert_inertia()
        .equals("action", json!({ "url": "/admin/posts", "method": "post" }))
        .equals("values", json!({}))
        .equals(
            "form.fields.0",
            json!({
                "type": "text",
                "name": "title",
                "label": "Title",
                "required": true,
                "placeholder": "A great title",
                "helperText": null,
                "props": { "inputType": "text", "maxLength": 255, "characterCount": true },
                "columnSpan": "full",
                // `after_state_updated` makes the field live, without validating each change.
                "live": { "on": "change", "validate": false },
            }),
        );
}

#[laravel::test]
async fn a_post_requires_a_title(app: Application) {
    app.post("/admin/posts")
        .form([("body", "No title")])
        .await
        .assert_redirect();

    app.assert_database_count("posts", 0).await;
}

#[laravel::test]
async fn a_post_can_be_stored(app: Application) {
    let response = app
        .post("/admin/posts")
        .form([("title", "Hello"), ("body", "World"), ("status", "published")])
        .await;

    response.assert_redirect_to("/admin/posts");
    app.assert_database_has(
        "posts",
        json!({ "title": "Hello", "body": "World", "status": "published" }),
    )
    .await;
}

#[laravel::test]
async fn the_edit_page_shows_the_form_values(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    let url = format!("/admin/posts/{}/edit", post.id);
    let response = app.get(&url).await;
    assert_component(&response, "admin/resources/Edit");
    response
        .assert_inertia()
        .equals(
            "values",
            json!({
                "title": post.title,
                "slug": null,
                "body": post.body,
                "status": "draft",
                "author_id": null,
                "tags": [],
                "country_id": null,
                "city_id": null,
                "featured": false,
                "feature_reason": null,
                "published_at": null,
                "keywords": null,
                "cover": null,
                "attachments": null,
                "summary": null,
                "notes": null,
            }),
        )
        .equals(
            "action",
            json!({ "url": format!("/admin/posts/{}", post.id), "method": "put" }),
        )
        .equals("deleteUrl", format!("/admin/posts/{}", post.id));

    Ok(())
}

#[laravel::test]
async fn a_post_can_be_updated(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    app.put(format!("/admin/posts/{}", post.id))
        .form([("title", "Renamed"), ("body", "Changed"), ("status", "published")])
        .await
        .assert_redirect_to("/admin/posts");

    app.assert_database_has("posts", json!({ "id": post.id, "title": "Renamed", "body": "Changed" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn a_post_can_be_deleted(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    app.delete(format!("/admin/posts/{}", post.id))
        .await
        .assert_redirect_to("/admin/posts");

    app.assert_database_count("posts", 0).await;

    Ok(())
}

#[laravel::test]
async fn unknown_resources_and_records_are_not_found(app: Application) {
    app.get("/admin/nothing").await.assert_not_found();
    app.get("/admin/nothing/create").await.assert_not_found();
    app.get("/admin/posts/999999/edit").await.assert_not_found();
    app.get("/admin/posts/abc/edit").await.assert_not_found();
    app.get("/admin/reports/create").await.assert_not_found();
}

#[laravel::test]
async fn custom_pages_render_with_their_props(app: Application) -> laravel::Result<()> {
    Post::factory().count(4).create().await?;

    let response = app.get("/admin/reports").await;
    assert_component(&response, "admin/Reports");
    response
        .assert_inertia()
        .equals("title", "Reports")
        .equals("totalPosts", 4)
        .equals("admin.navigation.3.items.0.active", true)
        .equals(
            "breadcrumbs",
            json!([{ "label": "Dashboard", "url": "/admin" }, { "label": "Reports", "url": null }]),
        );

    Ok(())
}
