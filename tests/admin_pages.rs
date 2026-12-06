//! The view page, custom resource pages, standalone pages with several segments, and route precedence.

use app::models::{Author, Post};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

fn assert_component(response: &TestResponse, expected: &str) {
    assert_eq!(response.assert_inertia().page().component, expected);
}

async fn post(title: &str, featured: bool) -> laravel::Result<Post> {
    create!(Post {
        title,
        body: "one two three four five",
        featured,
    })
    .await
}

#[laravel::test]
async fn the_view_page_shows_the_record_read_only(app: Application) -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    let post = create!(Post {
        title: "Hello",
        author_id: ann.id
    })
    .await?;
    let url = format!("/admin/posts/{}", post.id);

    let response = app.get(&url).await;
    assert_component(&response, "admin/resources/View");
    response
        .assert_inertia()
        .equals("title", "Hello")
        .equals("record", json!({ "key": post.id.to_string(), "title": "Hello" }))
        .equals("values.title", "Hello")
        .equals("infolist.fields.0.type", "text-entry")
        .equals("editUrl", format!("{url}/edit"))
        .equals("deleteUrl", url.as_str())
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "Posts", "url": "/admin/posts" },
                { "label": "Hello", "url": null },
            ]),
        )
        .equals(
            "subNavigation",
            json!([
                { "label": "View", "url": url, "active": true, "icon": "eye", "badge": null },
                { "label": "Edit", "url": format!("{url}/edit"), "active": false, "icon": "pencil", "badge": null },
                { "label": "Analytics", "url": format!("{url}/analytics"), "active": false, "icon": "chart", "badge": null },
            ]),
        );

    let page = response.assert_inertia();
    assert_eq!(page.prop("values").unwrap()["author.name"], "Ann");

    app.get("/admin/posts/999999").await.assert_not_found();
    app.get("/admin/posts/abc").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_view_page_hides_buttons_the_user_may_not_use(app: Application) -> laravel::Result<()> {
    let featured = post("Pinned", true).await?;

    app.get(format!("/admin/posts/{}", featured.id))
        .await
        .assert_inertia()
        .equals("deleteUrl", json!(null))
        .has("editUrl");

    Ok(())
}

#[laravel::test]
async fn the_edit_page_has_breadcrumbs_and_tabs(app: Application) -> laravel::Result<()> {
    let post = post("Hello", false).await?;
    let url = format!("/admin/posts/{}", post.id);

    app.get(format!("{url}/edit"))
        .await
        .assert_inertia()
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "Posts", "url": "/admin/posts" },
                { "label": "Hello", "url": url },
                { "label": "Edit", "url": null },
            ]),
        )
        .equals("subNavigation.1.label", "Edit")
        .equals("subNavigation.1.active", true)
        .equals("subNavigation.0.active", false);

    app.get("/admin/posts/create").await.assert_inertia().equals(
        "breadcrumbs",
        json!([
            { "label": "Dashboard", "url": "/admin" },
            { "label": "Posts", "url": "/admin/posts" },
            { "label": "Create", "url": null },
        ]),
    );

    Ok(())
}

#[laravel::test]
async fn record_pages_receive_the_record(app: Application) -> laravel::Result<()> {
    let post = post("Hello", true).await?;
    let url = format!("/admin/posts/{}", post.id);

    let response = app.get(format!("{url}/analytics")).await;
    assert_component(&response, "admin/posts/Analytics");
    response
        .assert_inertia()
        .equals("title", "Analytics")
        .equals("words", 5)
        .equals("readingMinutes", 1)
        .equals("featured", true)
        .equals("record.title", "Hello")
        .equals("resource.slug", "posts")
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "Posts", "url": "/admin/posts" },
                { "label": "Hello", "url": url },
                { "label": "Analytics", "url": null },
            ]),
        )
        .equals("subNavigation.2.active", true);

    app.get("/admin/posts/999999/analytics").await.assert_not_found();
    app.get(format!("{url}/nothing")).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn collection_pages_render_beside_the_index(app: Application) -> laravel::Result<()> {
    let response = app.get("/admin/posts/import").await;
    assert_component(&response, "admin/posts/Import");
    response
        .assert_inertia()
        .equals("title", "Import")
        .equals("statuses.0", json!(["draft", "Draft"]))
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "Posts", "url": "/admin/posts" },
                { "label": "Import", "url": null },
            ]),
        )
        .missing("subNavigation");

    Ok(())
}

#[laravel::test]
async fn fixed_segments_win_over_record_keys(app: Application) -> laravel::Result<()> {
    post("Hello", false).await?;

    assert_component(&app.get("/admin/posts/create").await, "admin/resources/Create");
    assert_component(&app.get("/admin/posts/import").await, "admin/posts/Import");
    app.get("/admin/posts/options/tags").await.assert_ok();
    app.get("/admin/posts/filter-options/tags").await.assert_ok();
    // `actions` is a POST-only prefix, so a GET finds no record named like it.
    app.get("/admin/posts/actions").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn pages_can_have_several_segments_and_a_parent(app: Application) -> laravel::Result<()> {
    let response = app.get("/admin/settings/billing").await;
    assert_component(&response, "admin/Settings");
    response
        .assert_inertia()
        .equals("title", "Billing")
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "Billing", "url": null },
            ]),
        )
        .equals("admin.navigation.4.label", "Settings")
        .equals("admin.navigation.4.items.0.label", "General")
        .equals("admin.navigation.4.items.0.url", "/admin/settings/general")
        .equals("admin.navigation.4.items.0.active", false)
        .equals("admin.navigation.4.items.1.label", "Billing")
        .equals("admin.navigation.4.items.1.icon", "credit-card")
        .equals("admin.navigation.4.items.1.active", true);

    let response = app.get("/admin/reports/traffic").await;
    response
        .assert_inertia()
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "Reports", "url": "/admin/reports" },
                { "label": "Traffic", "url": null },
            ]),
        )
        .equals("admin.navigation.3.label", "Insights")
        .equals("admin.navigation.3.items.0.label", "Reports")
        .equals("admin.navigation.3.items.0.active", true)
        .equals(
            "admin.navigation.3.items.0.children",
            json!([
                { "label": "Overview", "url": "/admin/reports", "active": false, "icon": null, "badge": null },
                { "label": "Traffic", "url": "/admin/reports/traffic", "active": true, "icon": null, "badge": null },
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn the_navigation_groups_items_in_the_panels_order(app: Application) -> laravel::Result<()> {
    post("Hello", false).await?;
    post("Another", false).await?;

    let response = app.get("/admin").await;
    let inertia = response.assert_inertia();
    inertia
        .equals("admin.navigation.0.label", json!(null))
        .equals("admin.navigation.1.label", "Content")
        .equals("admin.navigation.2.label", "People")
        .equals("admin.navigation.3.label", "Insights")
        .equals("admin.navigation.4.label", "Settings")
        .equals("admin.navigation.1.items.0.label", "Posts")
        .equals("admin.navigation.1.items.0.badge", "2")
        .equals("admin.navigation.1.items.1.label", "Tags")
        .equals("admin.navigation.1.items.1.icon", "tags")
        .equals("admin.navigation.2.items.0.icon", "users")
        .equals("admin.user", json!(null));

    Ok(())
}
