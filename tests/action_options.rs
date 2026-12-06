use app::models::{Author, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

async fn author(name: &str) -> laravel::Result<Author> {
    create!(Author {
        name,
        email: format!("{}@example.com", name.to_lowercase()),
    })
    .await
}

#[laravel::test]
async fn an_action_form_searches_its_relationship_options_on_the_server(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    author("Bob").await?;
    author("Anders").await?;

    // The dialog's select is searchable and ships no options, instead of every author.
    app.get("/admin/posts")
        .await
        .assert_inertia()
        .equals("table.bulkActions.1.name", "assign_author")
        .equals("table.bulkActions.1.form.fields.0.props.searchable", true)
        .equals(
            "table.bulkActions.1.form.fields.0.props.optionsUrl",
            "/admin/posts/actions/assign_author/options/author_id",
        )
        .equals("table.bulkActions.1.form.fields.0.props.options", json!([]));

    let found = app
        .get("/admin/posts/actions/assign_author/options/author_id?search=an")
        .await
        .json();
    assert_eq!(found["hasMore"], false);
    let labels: Vec<&str> = found["options"]
        .as_array()
        .map(|options| options.iter().filter_map(|option| option["label"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(labels, ["Anders", "Ann"]);

    // The chosen option is accepted by the action itself.
    let post = create!(Post { title: "Unowned" }).await?;
    app.post("/admin/posts/actions/assign_author")
        .json(json!({ "keys": [post.id], "data": { "author_id": ann.id } }))
        .await
        .assert_redirect();
    assert_eq!(Post::find_or_fail(post.id).await?.author_id, Some(ann.id));

    Ok(())
}

#[laravel::test]
async fn only_relationship_fields_of_actions_with_forms_have_options(app: Application) -> laravel::Result<()> {
    author("Ann").await?;

    // An unknown action, an action without a form, and a field that is not a relationship.
    for url in [
        "/admin/posts/actions/nope/options/author_id",
        "/admin/posts/actions/publish_selected/options/author_id",
        "/admin/posts/actions/assign_author/options/title",
        "/admin/posts/actions/assign_author/options/nope",
        "/admin/posts/actions/change_status/options/status",
    ] {
        app.get(url).await.assert_status(404);
    }

    Ok(())
}

#[laravel::test]
async fn a_table_outside_the_panel_gets_the_same_endpoint(app: Application) -> laravel::Result<()> {
    author("Ann").await?;

    app.get("/posts")
        .await
        .assert_inertia()
        .equals("table.bulkActions.1.name", "assign_author")
        .equals(
            "table.bulkActions.1.form.fields.0.props.optionsUrl",
            "/posts/actions/assign_author/options/author_id",
        );

    let found = app
        .get("/posts/actions/assign_author/options/author_id?search=ann")
        .await
        .json();
    assert_eq!(found["options"][0]["label"], "Ann");
    app.get("/posts/actions/publish_selected/options/author_id")
        .await
        .assert_status(404);

    Ok(())
}
