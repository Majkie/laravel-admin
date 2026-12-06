//! A resource nested under a parent record: `/admin/authors/{author}/posts`.

use app::models::{Author, Post};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn author(name: &str) -> laravel::Result<Author> {
    create!(Author {
        name,
        email: format!("{}@example.com", name.to_lowercase()),
    })
    .await
}

async fn post(title: &str, author: &Author) -> laravel::Result<Post> {
    create!(Post {
        title,
        author_id: author.id
    })
    .await
}

fn row_titles(response: &TestResponse) -> Vec<String> {
    let mut titles: Vec<_> = response
        .assert_inertia()
        .prop("table.rows.data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|row| row["values"]["title"].as_str().unwrap_or_default().to_owned())
        .collect();
    titles.sort();
    titles
}

#[laravel::test]
async fn the_nested_index_lists_only_the_parents_rows(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    let mine = post("Ann's post", &ann).await?;
    post("Bob's post", &bob).await?;

    let base = format!("/admin/authors/{}/posts", ann.id);
    let response = app.get(&base).await;
    response.assert_ok();
    assert_eq!(response.assert_inertia().page().component, "admin/resources/Index");
    let inertia = response.assert_inertia();
    inertia
        .equals("resource.indexUrl", base.as_str())
        .equals("resource.createUrl", format!("{base}/create"))
        .equals("table.actionsUrl", format!("{base}/actions"))
        .has_count("table.headerActions", 0)
        .equals(
            "table.rows.data.0.url",
            format!("{base}/{}", mine.id),
        )
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "Authors", "url": "/admin/authors" },
                { "label": "Ann", "url": format!("/admin/authors/{}", ann.id) },
                { "label": "Posts", "url": null },
            ]),
        )
        .equals(
            "subNavigation",
            json!([
                { "label": "View", "url": format!("/admin/authors/{}", ann.id), "active": false, "icon": "eye", "badge": null },
                { "label": "Edit", "url": format!("/admin/authors/{}/edit", ann.id), "active": false, "icon": "pencil", "badge": null },
                { "label": "Posts", "url": base, "active": true, "icon": "list", "badge": null },
            ]),
        )
        .equals("admin.navigation.2.items.0.active", true);
    assert_eq!(row_titles(&response), ["Ann's post"]);
    let filters = inertia
        .prop("table.filters")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert!(filters.iter().all(|filter| filter["name"] != "author_id"));

    app.get("/admin/authors/999/posts").await.assert_not_found();
    app.get("/admin/authors/abc/posts").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_nested_create_page_leaves_out_the_foreign_key(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let base = format!("/admin/authors/{}/posts", ann.id);

    let response = app.get(format!("{base}/create")).await;
    let inertia = response.assert_inertia();
    inertia
        .equals("action", json!({ "url": base, "method": "post" }))
        .equals("resource.indexUrl", base.as_str())
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "Authors", "url": "/admin/authors" },
                { "label": "Ann", "url": format!("/admin/authors/{}", ann.id) },
                { "label": "Posts", "url": base },
                { "label": "Create", "url": null },
            ]),
        );
    let fields = inertia
        .prop("form.fields")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let names: Vec<_> = fields.iter().filter_map(|field| field["name"].as_str()).collect();
    assert!(names.contains(&"title"));
    assert!(!names.contains(&"author_id"), "{names:?}");

    Ok(())
}

#[laravel::test]
async fn storing_sets_the_foreign_key_whatever_the_client_sends(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    let base = format!("/admin/authors/{}/posts", ann.id);

    app.post(&base)
        .form([
            ("title", "Hello"),
            ("status", "draft"),
            ("author_id", &bob.id.to_string()),
        ])
        .await
        .assert_redirect_to(&base);

    app.assert_database_has("posts", json!({ "title": "Hello", "author_id": ann.id }))
        .await;
    app.assert_database_count("posts", 1).await;

    // A validation failure goes back to the form and stores nothing.
    app.post(&base).form([("status", "draft")]).await.assert_redirect();
    app.assert_database_count("posts", 1).await;

    Ok(())
}

#[laravel::test]
async fn nested_records_edit_update_and_delete_inside_the_parent(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let mine = post("Mine", &ann).await?;
    let base = format!("/admin/authors/{}/posts", ann.id);
    let url = format!("{base}/{}", mine.id);

    let response = app.get(format!("{url}/edit")).await;
    response
        .assert_inertia()
        .equals("action", json!({ "url": url, "method": "put" }))
        .equals("deleteUrl", url.as_str())
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "Authors", "url": "/admin/authors" },
                { "label": "Ann", "url": format!("/admin/authors/{}", ann.id) },
                { "label": "Posts", "url": base },
                { "label": "Mine", "url": url },
                { "label": "Edit", "url": null },
            ]),
        )
        .missing("values.author_id");

    // The form has no foreign key, and the update must not clear it.
    app.put(&url)
        .form([("title", "Renamed"), ("status", "published")])
        .await
        .assert_redirect_to(&base);
    app.assert_database_has(
        "posts",
        json!({ "id": mine.id, "title": "Renamed", "author_id": ann.id }),
    )
    .await;

    app.delete(&url).await.assert_redirect_to(&base);
    app.assert_database_count("posts", 0).await;

    Ok(())
}

#[laravel::test]
async fn another_parents_records_are_not_found(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    let theirs = post("Bob's", &bob).await?;
    let url = format!("/admin/authors/{}/posts/{}", ann.id, theirs.id);

    app.get(&url).await.assert_not_found();
    app.get(format!("{url}/edit")).await.assert_not_found();
    app.put(&url)
        .form([("title", "Stolen"), ("status", "draft")])
        .await
        .assert_not_found();
    app.delete(&url).await.assert_not_found();
    app.get(format!("{url}/analytics")).await.assert_not_found();
    app.post(format!("/admin/authors/{}/posts/actions/delete", ann.id))
        .json(json!({ "keys": [theirs.id] }))
        .await
        .assert_not_found();

    app.assert_database_has(
        "posts",
        json!({ "id": theirs.id, "title": "Bob's", "author_id": bob.id }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn actions_and_options_work_under_the_nested_url(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let draft = post("Draft", &ann).await?;
    let base = format!("/admin/authors/{}/posts", ann.id);

    app.post(format!("{base}/actions/publish"))
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_redirect();
    app.assert_database_has("posts", json!({ "id": draft.id, "status": "published" }))
        .await;

    app.get(format!("{base}/options/tags")).await.assert_ok();
    app.get(format!("{base}/filter-options/tags")).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn the_parents_pages_link_to_the_nested_resource(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let mine = post("Mine", &ann).await?;
    let base = format!("/admin/authors/{}/posts", ann.id);

    let response = app.get(format!("/admin/authors/{}/edit", ann.id)).await;
    response
        .assert_inertia()
        .equals("relations.0.createUrl", format!("{base}/create"))
        .equals("relations.0.table.actionsUrl", format!("{base}/actions"))
        .equals("relations.0.table.rows.data.0.url", format!("{base}/{}", mine.id))
        .equals(
            "subNavigation",
            json!([
                { "label": "View", "url": format!("/admin/authors/{}", ann.id), "active": false, "icon": "eye", "badge": null },
                { "label": "Edit", "url": format!("/admin/authors/{}/edit", ann.id), "active": true, "icon": "pencil", "badge": null },
                { "label": "Posts", "url": base, "active": false, "icon": "list", "badge": null },
            ]),
        );

    // The same resource is still served at its own URL.
    app.get("/admin/posts").await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn the_nested_index_widgets_count_only_the_parents_rows(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    post("Ann's draft", &ann).await?;
    post("Ann's other draft", &ann).await?;
    create!(Post {
        title: "Ann's feature",
        status: "published",
        featured: true,
        author_id: ann.id
    })
    .await?;
    post("Bob's draft", &bob).await?;
    create!(Post {
        title: "Bob's feature",
        status: "published",
        featured: true,
        author_id: bob.id
    })
    .await?;
    create!(Post {
        title: "Bob's other feature",
        status: "published",
        featured: true,
        author_id: bob.id
    })
    .await?;

    // The top-level index counts everything.
    let top = app
        .get("/admin/posts")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    top.equals("widgets.0.props.label", "Drafts")
        .equals("widgets.0.props.value", 3)
        .equals("widgets.1.props.label", "Featured")
        .equals("widgets.1.props.value", 3);

    let nested = app
        .get(format!("/admin/authors/{}/posts", ann.id))
        .await
        .assert_inertia()
        .deferred("default", &["widgets"])
        .load_deferred_props()
        .await;
    nested
        .equals("widgets.0.props.value", 2)
        .equals("widgets.1.props.value", 1);

    let nested = app
        .get(format!("/admin/authors/{}/posts", bob.id))
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    nested
        .equals("widgets.0.props.value", 1)
        .equals("widgets.1.props.value", 2);

    // An author without posts counts zero, not everything.
    let eve = author("Eve").await?;
    app.get(format!("/admin/authors/{}/posts", eve.id))
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .equals("widgets.0.props.value", 0)
        .equals("widgets.1.props.value", 0);

    Ok(())
}
