use app::models::{Author, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

async fn post(title: &str, status: &str) -> laravel::Result<Post> {
    create!(Post { title, status }).await
}

async fn status_of(post: &Post) -> laravel::Result<String> {
    Ok(Post::find_or_fail(post.id).await?.status)
}

// Schema and per-row visibility

#[laravel::test]
async fn the_table_describes_its_actions(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft").await?;
    let live = post("Live", "published").await?;

    let page = app.get("/admin/posts").await.assert_inertia();
    page.equals("table.actionsUrl", "/admin/posts/actions")
        .has_count("table.actions", 6)
        .equals("table.actions.0.name", "view")
        .equals("table.actions.0.link", true)
        .equals("table.actions.1.name", "edit")
        .equals("table.actions.1.link", true)
        .equals("table.actions.2.name", "publish")
        .equals("table.actions.2.icon", "check")
        .equals("table.actions.2.color", "green")
        .equals(
            "table.actions.2.confirmation",
            json!({
                "heading": "Publish",
                "description": "The post goes live right away.",
                "confirmLabel": "Publish",
            }),
        )
        .equals("table.actions.2.form", json!(null))
        .equals(
            "table.actions.3.confirmation",
            json!({ "heading": "Change status", "description": null, "confirmLabel": "Save status" }),
        )
        .equals("table.actions.3.form.fields.0.name", "status")
        .equals("table.actions.3.form.fields.0.props.options.1.value", "published")
        .equals("table.actions.4.name", "change_location")
        .equals(
            "table.actions.5.confirmation",
            json!({ "heading": "Delete this post?", "description": "This can’t be undone.", "confirmLabel": "Delete" }),
        )
        .equals("table.bulkActions.0.name", "publish_selected")
        .equals("table.bulkActions.0.confirmation.heading", "Publish selected posts?")
        .equals("table.bulkActions.1.name", "assign_author")
        .equals("table.bulkActions.2.name", "delete_bulk")
        .equals("table.bulkActions.2.confirmation.heading", "Delete selected posts?")
        .equals("table.headerActions.0.name", "publish_all_drafts")
        .has_count("table.headerActions", 1);

    // A draft offers every action; a published row hides "publish"; view and edit link to their pages.
    let rows = page.prop("table.rows.data").cloned().unwrap_or_default();
    let names = |id: i64| -> Vec<String> {
        let row = rows
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["key"] == json!(id.to_string())))
            .expect("row is listed");
        row["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|action| action["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        names(draft.id),
        ["view", "edit", "publish", "change_status", "change_location", "delete"]
    );
    assert_eq!(
        names(live.id),
        ["view", "edit", "change_status", "change_location", "delete"]
    );
    let edit_url = rows
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["key"] == json!(draft.id.to_string())))
        .map(|row| (row["actions"][0]["url"].clone(), row["actions"][1]["url"].clone()));
    assert_eq!(
        edit_url,
        Some((
            json!(format!("/admin/posts/{}", draft.id)),
            json!(format!("/admin/posts/{}/edit", draft.id))
        ))
    );

    Ok(())
}

#[laravel::test]
async fn resources_serialize_their_default_actions(app: Application) {
    app.get("/admin/authors")
        .await
        .assert_inertia()
        .has_count("table.actions", 5)
        .equals("table.actions.1.name", "delete")
        .has_count("table.bulkActions", 4);
}

// Row actions

#[laravel::test]
async fn a_row_action_runs_and_toasts(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft").await?;

    app.post("/admin/posts/actions/publish")
        .from("/admin/posts?page=1")
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_redirect_back();
    assert_eq!(status_of(&draft).await?, "published");

    let page = app
        .post("/admin/posts/actions/change_status")
        .from("/admin/posts")
        .json(json!({ "keys": [draft.id.to_string()], "data": { "status": "draft" } }))
        .follow_redirects()
        .await
        .assert_inertia();
    page.flash("notifications.0.title", "Status changed.");
    assert_eq!(status_of(&draft).await?, "draft");

    Ok(())
}

#[laravel::test]
async fn a_hidden_action_is_refused_on_the_server(app: Application) -> laravel::Result<()> {
    let live = post("Live", "published").await?;

    app.post("/admin/posts/actions/publish")
        .json(json!({ "keys": [live.id] }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn action_forms_are_validated(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft").await?;

    app.post("/admin/posts/actions/change_status")
        .json(json!({ "keys": [draft.id], "data": { "status": "archived" } }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["status"]);

    app.post("/admin/posts/actions/change_status")
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_invalid(&["status"]);

    app.post("/admin/posts/actions/change_status")
        .from("/admin/posts")
        .json(json!({ "keys": [draft.id], "data": { "status": "archived" } }))
        .header("Accept", "text/html")
        .header("X-Inertia", "true")
        .await
        .assert_redirect_back_with_errors(&["status"]);

    assert_eq!(status_of(&draft).await?, "draft");

    Ok(())
}

#[laravel::test]
async fn unknown_actions_and_keys_are_not_found(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft").await?;

    app.post("/admin/posts/actions/explode")
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_not_found();
    app.post("/admin/posts/actions/publish")
        .json(json!({ "keys": [draft.id + 1000] }))
        .await
        .assert_not_found();
    app.post("/admin/posts/actions/publish")
        .json(json!({ "keys": ["abc"] }))
        .await
        .assert_not_found();
    app.post("/admin/nothing/actions/publish")
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_not_found();
    // A link action and a bulk-only action are not runnable as row actions.
    app.post("/admin/posts/actions/edit")
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_not_found();
    app.post("/admin/posts/actions/publish_all_drafts")
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_not_found();
    app.post("/admin/posts/actions/publish")
        .json(json!({}))
        .await
        .assert_not_found();
    app.post("/admin/posts/actions/publish")
        .json(json!({ "keys": "1" }))
        .await
        .assert_unprocessable();

    assert_eq!(status_of(&draft).await?, "draft");

    Ok(())
}

#[laravel::test]
async fn a_row_can_be_deleted_with_the_default_action(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft").await?;
    let other = post("Other", "draft").await?;

    app.post("/admin/posts/actions/delete")
        .from("/admin/posts")
        .json(json!({ "keys": [draft.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Post deleted.");

    app.assert_database_count("posts", 1).await;
    app.assert_database_has("posts", json!({ "id": other.id })).await;

    Ok(())
}

#[laravel::test]
async fn resources_get_default_actions(app: Application) -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;

    app.post("/admin/authors/actions/delete")
        .from("/admin/authors")
        .json(json!({ "keys": [ann.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Author deleted.");

    app.assert_database_count("authors", 1).await;
    app.get("/admin/authors")
        .await
        .assert_inertia()
        .has_count("table.rows.data", 0);

    Ok(())
}

// Bulk and header actions

#[laravel::test]
async fn a_bulk_action_runs_on_the_selected_rows(app: Application) -> laravel::Result<()> {
    let first = post("First", "draft").await?;
    let second = post("Second", "draft").await?;
    let untouched = post("Untouched", "draft").await?;

    app.post("/admin/posts/actions/publish_selected")
        .from("/admin/posts")
        .json(json!({ "keys": [first.id, second.id, second.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Posts published.");

    assert_eq!(status_of(&first).await?, "published");
    assert_eq!(status_of(&second).await?, "published");
    assert_eq!(status_of(&untouched).await?, "draft");

    Ok(())
}

#[laravel::test]
async fn a_bulk_action_skips_rows_it_is_hidden_for(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft").await?;
    let live = post("Live", "published").await?;

    app.post("/admin/posts/actions/publish_selected")
        .from("/admin/posts")
        .json(json!({ "keys": [draft.id, live.id] }))
        .await
        .assert_redirect_back();
    assert_eq!(status_of(&draft).await?, "published");

    app.post("/admin/posts/actions/publish_selected")
        .json(json!({ "keys": [draft.id, live.id] }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn bulk_delete_removes_the_selected_rows(app: Application) -> laravel::Result<()> {
    let first = post("First", "draft").await?;
    let second = post("Second", "published").await?;
    post("Third", "draft").await?;

    app.post("/admin/posts/actions/delete_bulk")
        .from("/admin/posts")
        .json(json!({ "keys": [first.id, second.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "2 posts deleted.");

    app.assert_database_count("posts", 1).await;

    app.post("/admin/posts/actions/delete_bulk")
        .json(json!({ "keys": [first.id, 99999] }))
        .await
        .assert_not_found();
    app.assert_database_count("posts", 1).await;

    Ok(())
}

#[laravel::test]
async fn a_header_action_runs_without_records(app: Application) -> laravel::Result<()> {
    let first = post("First", "draft").await?;
    let second = post("Second", "draft").await?;

    app.post("/admin/posts/actions/publish_all_drafts")
        .from("/admin/posts")
        .json(json!({}))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Drafts published.");

    assert_eq!(status_of(&first).await?, "published");
    assert_eq!(status_of(&second).await?, "published");

    Ok(())
}

// Outside the panel

#[laravel::test]
async fn actions_work_on_a_table_outside_the_panel(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft").await?;
    let other = post("Other", "draft").await?;

    let page = app.get("/posts").await.assert_inertia();
    page.missing("admin")
        .equals("table.actionsUrl", "/posts/actions")
        .equals("table.actions.0.name", "publish")
        .equals("table.actions.1.name", "delete")
        .equals("table.bulkActions.0.name", "publish_selected");

    app.post("/posts/actions/publish")
        .from("/posts")
        .json(json!({ "keys": [draft.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Post published.");
    assert_eq!(status_of(&draft).await?, "published");

    app.post("/posts/actions/publish")
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_forbidden();
    app.post("/posts/actions/nothing")
        .json(json!({ "keys": [other.id] }))
        .await
        .assert_not_found();

    app.post("/posts/actions/delete_bulk")
        .from("/posts")
        .json(json!({ "keys": [draft.id, other.id] }))
        .await
        .assert_redirect_back();
    app.assert_database_count("posts", 0).await;

    Ok(())
}

// Partial reloads

#[laravel::test]
async fn paging_a_table_can_reload_only_its_prop(app: Application) -> laravel::Result<()> {
    for index in 0..20 {
        post(&format!("Post {index}"), "draft").await?;
    }

    let page = app.get("/admin/posts?page=2").await.assert_inertia();
    page.reload_only(&["table"])
        .await
        .has("table")
        .equals("table.rows.current_page", 2)
        .missing("resource")
        .missing("form")
        .missing("widgets");

    Ok(())
}

#[laravel::test]
async fn relation_tables_reload_without_the_form(app: Application) -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    create!(Post {
        title: "Mine",
        author_id: ann.id
    })
    .await?;

    let page = app
        .get(format!("/admin/authors/{}/edit", ann.id))
        .await
        .assert_inertia();
    page.has("form").has_count("relations", 1);
    page.reload_only(&["relations"])
        .await
        .has_count("relations", 1)
        .equals(
            "relations.0.table.actionsUrl",
            format!("/admin/authors/{}/posts/actions", ann.id),
        )
        .missing("form")
        .missing("values")
        .missing("resource");

    Ok(())
}

#[laravel::test]
async fn the_table_widget_reloads_only_widgets(app: Application) -> laravel::Result<()> {
    post("Hello", "draft").await?;

    let page = app.get("/admin?latest_posts_page=1").await.assert_inertia();
    page.reload_only(&["widgets"])
        .await
        .has("widgets")
        .missing("resources")
        .missing("title");

    Ok(())
}

#[laravel::test]
async fn the_standalone_page_reloads_only_its_table(app: Application) -> laravel::Result<()> {
    post("Hello", "draft").await?;

    app.get("/posts?sort=title")
        .await
        .assert_inertia()
        .reload_only(&["table"])
        .await
        .has("table")
        .missing("widgets");

    Ok(())
}

// Authorization in the playground: featured posts cannot be deleted.

#[laravel::test]
async fn featured_posts_cannot_be_deleted(app: Application) -> laravel::Result<()> {
    let featured = create!(Post {
        title: "Pinned",
        featured: true
    })
    .await?;
    let plain = post("Plain", "draft").await?;

    let page = app.get("/admin/posts").await.assert_inertia();
    let rows = page.prop("table.rows.data").cloned().unwrap_or_default();
    let names = |id: i64| -> Vec<String> {
        let row = rows
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["key"] == json!(id.to_string())))
            .expect("row is listed");
        row["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|action| action["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        names(featured.id),
        ["view", "edit", "publish", "change_status", "change_location"]
    );
    assert_eq!(
        names(plain.id),
        ["view", "edit", "publish", "change_status", "change_location", "delete"]
    );

    app.post("/admin/posts/actions/delete")
        .json(json!({ "keys": [featured.id] }))
        .await
        .assert_forbidden();
    app.post("/admin/posts/actions/delete_bulk")
        .json(json!({ "keys": [featured.id] }))
        .await
        .assert_forbidden();
    app.delete(format!("/admin/posts/{}", featured.id))
        .await
        .assert_forbidden();
    app.get(format!("/admin/posts/{}/edit", featured.id))
        .await
        .assert_inertia()
        .equals("deleteUrl", json!(null));
    app.assert_database_count("posts", 2).await;

    Ok(())
}

#[laravel::test]
async fn a_row_action_form_opens_with_the_posts_status(app: Application) -> laravel::Result<()> {
    let live = post("Live", "published").await?;

    let page = app.get("/admin/posts").await.assert_inertia();
    page.equals("table.rows.data.0.actions.2.name", "change_status")
        .equals("table.rows.data.0.actions.2.values", json!({ "status": "published" }));
    assert_eq!(
        page.prop("table.rows.data.0.key").cloned(),
        Some(json!(live.id.to_string()))
    );

    Ok(())
}
