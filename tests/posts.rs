use app::models::{Author, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

#[laravel::test]
async fn the_index_serves_a_table_outside_the_admin_panel(app: Application) -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    create!(Post {
        title: "Beta",
        status: "published",
        author_id: ann.id
    })
    .await?;
    create!(Post {
        title: "Alpha",
        status: "draft"
    })
    .await?;

    let response = app.get("/posts?sort=title").await;
    assert_eq!(response.assert_inertia().page().component, "posts/Index");
    response
        .assert_inertia()
        .missing("admin")
        .equals("table.rows.data.0.values.title", "Alpha")
        .equals("table.rows.data.1.values.author_id", "Ann")
        .equals("table.rows.data.0.url", Value::Null)
        .equals("table.filters.0.name", "status")
        .equals("table.searchable", true);

    app.get("/posts?filters[status]=published")
        .await
        .assert_inertia()
        .equals("table.rows.total", 1)
        .equals("table.rows.data.0.values.title", "Beta");

    Ok(())
}

#[laravel::test]
async fn the_create_page_renders_a_resolved_form(app: Application) -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;

    let response = app.get("/posts/create").await;
    assert_eq!(response.assert_inertia().page().component, "posts/Create");
    response
        .assert_inertia()
        .equals("action", json!({ "url": "/posts", "method": "post" }))
        .equals("values", json!({}))
        .equals("form.fields.0.name", "title")
        .equals(
            "form.fields.3.props.options",
            json!([{ "value": ann.id, "label": "Ann" }]),
        );

    Ok(())
}

#[laravel::test]
async fn a_post_can_be_stored(app: Application) -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;

    app.post("/posts")
        .json(json!({ "title": "Hello", "status": "published", "author_id": ann.id, "featured": true }))
        .await
        .assert_redirect_to("/posts");

    app.assert_database_has(
        "posts",
        json!({ "title": "Hello", "status": "published", "author_id": ann.id, "featured": true }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn an_invalid_post_is_rejected_with_errors(app: Application) {
    app.post("/posts")
        .from("/posts/create")
        .form([("title", ""), ("status", "archived")])
        .await
        .assert_redirect_back_with_errors(&["title", "status"]);

    app.post("/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Hi" }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[("status", "The Status field is required.")]);

    app.assert_database_count("posts", 0).await;
}
