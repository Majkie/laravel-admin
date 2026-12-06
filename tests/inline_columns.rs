//! Columns that edit a record in place, and the form fields the post form uses.

use app::models::{Post, Tag, Team, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

fn column_url(resource: &str, column: &str) -> String {
    format!("/admin/{resource}/actions/column:{column}")
}

#[laravel::test]
async fn a_toggle_column_saves_the_record(app: Application) -> laravel::Result<()> {
    let post = Post::factory().published().create().await?;

    app.post(column_url("posts", "featured"))
        .json(json!({ "key": post.id.to_string(), "value": true }))
        .await
        .assert_redirect();
    app.assert_database_has("posts", json!({ "id": post.id, "featured": true }))
        .await;

    app.post(column_url("posts", "featured"))
        .json(json!({ "key": post.id.to_string(), "value": false }))
        .await
        .assert_redirect();
    app.assert_database_has("posts", json!({ "id": post.id, "featured": false }))
        .await;
    Ok(())
}

#[laravel::test]
async fn a_text_input_column_validates_the_value(app: Application) -> laravel::Result<()> {
    let tag = create!(Tag { name: "old" }).await?;
    let url = column_url("tags", "name");

    app.post(&url)
        .json(json!({ "key": tag.id.to_string(), "value": "new" }))
        .await
        .assert_redirect();
    app.assert_database_has("tags", json!({ "id": tag.id, "name": "new" }))
        .await;

    for value in [json!(""), json!("x".repeat(300))] {
        app.post(&url)
            .header("Accept", "application/json")
            .json(json!({ "key": tag.id.to_string(), "value": value }))
            .await
            .assert_status(422)
            .assert_invalid(&["name"]);
    }
    app.assert_database_has("tags", json!({ "id": tag.id, "name": "new" }))
        .await;
    Ok(())
}

#[laravel::test]
async fn a_toggle_must_get_a_boolean(app: Application) -> laravel::Result<()> {
    let post = Post::factory().published().create().await?;

    app.post(column_url("posts", "featured"))
        .header("Accept", "application/json")
        .json(json!({ "key": post.id.to_string(), "value": "yes" }))
        .await
        .assert_status(422)
        .assert_invalid(&["featured"]);
    app.assert_database_has("posts", json!({ "id": post.id, "featured": false }))
        .await;
    Ok(())
}

#[laravel::test]
async fn a_disabled_cell_is_refused_and_marked_in_the_row(app: Application) -> laravel::Result<()> {
    let draft = Post::factory().create().await?;
    let published = Post::factory().published().create().await?;

    app.post(column_url("posts", "featured"))
        .json(json!({ "key": draft.id.to_string(), "value": true }))
        .await
        .assert_forbidden();
    app.assert_database_has("posts", json!({ "id": draft.id, "featured": false }))
        .await;

    let response = app.get("/admin/posts").await;
    let table = response.assert_inertia().prop("table").cloned().unwrap();
    let featured = table["columns"]
        .as_array()
        .unwrap()
        .iter()
        .find(|column| column["name"] == "featured")
        .unwrap();
    assert_eq!(featured["type"], "toggle");
    assert_eq!(featured["editable"], true);
    let rows = table["rows"]["data"].as_array().unwrap();
    let meta = |id: i64| {
        rows.iter()
            .find(|row| row["key"].as_str() == Some(&id.to_string()))
            .unwrap()["meta"]["featured"]
            .clone()
    };
    assert_eq!(meta(draft.id)["disabled"], true);
    assert!(meta(published.id).is_null() || meta(published.id).get("disabled").is_none());
    Ok(())
}

#[laravel::test]
async fn only_editable_columns_of_existing_records_can_be_saved(app: Application) -> laravel::Result<()> {
    let post = Post::factory().published().create().await?;

    app.post(column_url("posts", "title"))
        .json(json!({ "key": post.id.to_string(), "value": "Hacked" }))
        .await
        .assert_not_found();
    app.post(column_url("posts", "featured"))
        .json(json!({ "key": "999999", "value": true }))
        .await
        .assert_not_found();
    app.assert_database_has("posts", json!({ "id": post.id, "title": post.title }))
        .await;
    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn a_cell_outside_the_tenants_scope_is_a_404(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    let acme = create!(Team {
        name: "Acme",
        slug: "acme"
    })
    .await?;
    let globex = create!(Team {
        name: "Globex",
        slug: "globex"
    })
    .await?;
    acme.users().attach(&alice).await?;
    let mine = create!(Post {
        title: "Mine",
        status: "published",
        team_id: acme.id
    })
    .await?;
    let theirs = create!(Post {
        title: "Theirs",
        status: "published",
        team_id: globex.id
    })
    .await?;

    app.post("/admin/acme/posts/actions/column:featured")
        .acting_as(&alice)
        .json(json!({ "key": theirs.id.to_string(), "value": true }))
        .await
        .assert_not_found();
    app.post("/admin/globex/posts/actions/column:featured")
        .acting_as(&alice)
        .json(json!({ "key": theirs.id.to_string(), "value": true }))
        .await
        .assert_not_found();
    app.assert_database_has("posts", json!({ "id": theirs.id, "featured": false }))
        .await;

    app.post("/admin/acme/posts/actions/column:featured")
        .acting_as(&alice)
        .json(json!({ "key": mine.id.to_string(), "value": true }))
        .await
        .assert_redirect();
    app.assert_database_has("posts", json!({ "id": mine.id, "featured": true }))
        .await;
    Ok(())
}

#[laravel::test]
async fn a_post_saves_the_dates_tags_and_toggle_of_the_form(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/admin/posts")
        .json(json!({
            "title": "Hello", "status": "published", "published_at": "2026-06-01",
            "keywords": ["rust", "admin"], "featured": true, "feature_reason": "Because",
        }))
        .await;
    response.assert_redirect_to("/admin/posts");

    let post = Post::query().latest(Post::id).first().await?.unwrap();
    assert!(post.featured);
    assert_eq!(post.published_at.unwrap().to_string(), "2026-06-01");
    assert_eq!(post.keywords, Some(json!(["rust", "admin"])));

    let values = app.get(format!("/admin/posts/{}/edit", post.id)).await;
    values
        .assert_inertia()
        .equals("values.published_at", "2026-06-01")
        .equals("values.keywords", json!(["rust", "admin"]));
    Ok(())
}

#[laravel::test]
async fn the_form_rejects_a_bad_date_and_too_many_keywords(app: Application) {
    let keywords: Vec<String> = (0..9).map(|index| format!("k{index}")).collect();
    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Hello", "status": "draft", "published_at": "not a date", "keywords": keywords }))
        .await
        .assert_status(422)
        .assert_invalid(&["published_at", "keywords"]);
    app.assert_database_count("posts", 0).await;
}
