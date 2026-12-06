//! Bulk actions on a selection: the bulk actions each row allows, records skipped instead of refused, and
//! "select all matching" payloads.

use app::models::{Author, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn post(title: &str, status: &str, featured: bool) -> laravel::Result<Post> {
    create!(Post {
        title,
        status,
        featured
    })
    .await
}

async fn author(name: &str) -> laravel::Result<Author> {
    create!(Author {
        name,
        email: format!("{}@example.com", name.to_lowercase()),
    })
    .await
}

async fn status_of(post: &Post) -> laravel::Result<String> {
    Ok(Post::find_or_fail(post.id).await?.status)
}

fn bulk_actions_of(rows: &Value, post: &Post) -> Vec<String> {
    let row = rows
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["key"] == json!(post.id.to_string())))
        .expect("the row is listed");
    row["bulkActions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap().to_owned())
        .collect()
}

// What each row allows

#[laravel::test]
async fn each_row_lists_the_bulk_actions_that_are_allowed_for_it(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft", false).await?;
    let live = post("Live", "published", false).await?;
    let featured = post("Featured", "draft", true).await?;

    let page = app.get("/admin/posts").await.assert_inertia();
    let rows = page.prop("table.rows.data").cloned().unwrap();

    // Only drafts can be published, and featured posts cannot be deleted.
    assert_eq!(
        bulk_actions_of(&rows, &draft),
        ["publish_selected", "assign_author", "delete_bulk"]
    );
    assert_eq!(bulk_actions_of(&rows, &live), ["assign_author", "delete_bulk"]);
    assert_eq!(bulk_actions_of(&rows, &featured), ["publish_selected", "assign_author"]);

    Ok(())
}

#[laravel::test]
async fn rows_of_a_table_list_only_its_own_bulk_actions(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let page = app.get("/admin/authors").await.assert_inertia();
    page.equals("table.rows.data.0.key", ann.id.to_string())
        .equals("table.rows.data.0.bulkActions", json!(["delete_bulk", "export_bulk"]));

    Ok(())
}

// Skipped, not refused

#[laravel::test]
async fn a_bulk_action_skips_the_records_it_may_not_run_on_and_says_so(app: Application) -> laravel::Result<()> {
    let plain = post("Plain", "draft", false).await?;
    let other = post("Other", "published", false).await?;
    let featured = post("Featured", "draft", true).await?;

    let page = app
        .post("/admin/posts/actions/delete_bulk")
        .from("/admin/posts")
        .json(json!({ "keys": [plain.id, featured.id, other.id] }))
        .follow_redirects()
        .await
        .assert_inertia();
    page.flash("notifications.0.title", "2 posts deleted. 1 of 3 skipped.");

    app.assert_database_count("posts", 1).await;
    assert_eq!(status_of(&featured).await?, "draft");

    Ok(())
}

#[laravel::test]
async fn a_bulk_action_skips_records_that_are_not_visible_for_it(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft", false).await?;
    let live = post("Live", "published", false).await?;

    app.post("/admin/posts/actions/publish_selected")
        .from("/admin/posts")
        .json(json!({ "keys": [draft.id, live.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Posts published. 1 of 2 skipped.");
    assert_eq!(status_of(&draft).await?, "published");

    Ok(())
}

#[laravel::test]
async fn a_bulk_action_skips_keys_that_no_longer_exist(app: Application) -> laravel::Result<()> {
    let plain = post("Plain", "draft", false).await?;

    app.post("/admin/posts/actions/delete_bulk")
        .from("/admin/posts")
        .json(json!({ "keys": [plain.id, plain.id + 1000] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Post deleted. 1 of 2 skipped.");
    app.assert_database_count("posts", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_bulk_action_is_refused_when_nothing_is_left_to_run_on(app: Application) -> laravel::Result<()> {
    let featured = post("Featured", "draft", true).await?;
    let other = post("Other", "draft", true).await?;

    app.post("/admin/posts/actions/delete_bulk")
        .json(json!({ "keys": [featured.id, other.id] }))
        .await
        .assert_forbidden();
    app.post("/admin/posts/actions/delete_bulk")
        .json(json!({ "keys": [featured.id + 1000, other.id + 1000] }))
        .await
        .assert_not_found();
    app.assert_database_count("posts", 2).await;

    Ok(())
}

// Select all matching

#[laravel::test]
async fn a_bulk_action_runs_on_every_row_matching_the_search(app: Application) -> laravel::Result<()> {
    let alpha = post("Alpha one", "draft", false).await?;
    let alpha_two = post("Alpha two", "draft", false).await?;
    let beta = post("Beta", "draft", false).await?;

    app.post("/admin/posts/actions/publish_selected")
        .from("/admin/posts")
        .json(json!({ "matching": { "search": "alpha", "filters": {} } }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Posts published.")
        .missing("notifications.0.body");

    assert_eq!(status_of(&alpha).await?, "published");
    assert_eq!(status_of(&alpha_two).await?, "published");
    assert_eq!(status_of(&beta).await?, "draft");

    Ok(())
}

#[laravel::test]
async fn a_bulk_action_runs_on_every_row_matching_the_filters(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let draft = create!(Post {
        title: "Draft",
        author_id: ann.id
    })
    .await?;
    let live = create!(Post {
        title: "Live",
        status: "published",
        author_id: ann.id
    })
    .await?;
    let loose = post("Loose", "published", false).await?;

    app.post("/admin/posts/actions/delete_bulk")
        .from("/admin/posts")
        .json(json!({ "matching": { "filters": { "status": "published", "author_id": ann.id } } }))
        .await
        .assert_redirect_back();

    app.assert_database_missing("posts", json!({ "id": live.id })).await;
    app.assert_database_has("posts", json!({ "id": draft.id })).await;
    app.assert_database_has("posts", json!({ "id": loose.id })).await;

    // A filter value outside the filter's options is ignored, as the table ignores it.
    app.post("/admin/posts/actions/delete_bulk")
        .from("/admin/posts")
        .json(json!({ "matching": { "filters": { "status": "nonsense", "author_id": ann.id } } }))
        .await
        .assert_redirect_back();
    app.assert_database_missing("posts", json!({ "id": draft.id })).await;

    Ok(())
}

#[laravel::test]
async fn selecting_all_matching_still_skips_unauthorized_records_and_spans_batches(
    app: Application,
) -> laravel::Result<()> {
    for index in 0..205 {
        post(&format!("Draft {index}"), "draft", false).await?;
    }
    let featured = post("Featured", "draft", true).await?;

    app.post("/admin/posts/actions/delete_bulk")
        .from("/admin/posts")
        .json(json!({ "matching": { "filters": { "status": "draft" } } }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "205 posts deleted. 1 of 206 skipped.");

    app.assert_database_count("posts", 1).await;
    app.assert_database_has("posts", json!({ "id": featured.id })).await;

    Ok(())
}

#[laravel::test]
async fn selecting_all_matching_needs_a_bulk_action_and_something_to_match(app: Application) -> laravel::Result<()> {
    let plain = post("Plain", "draft", false).await?;

    app.post("/admin/posts/actions/publish_selected")
        .json(json!({ "matching": { "search": "nothing like it" } }))
        .await
        .assert_not_found();
    // Not a bulk action: the row action takes one record.
    app.post("/admin/posts/actions/publish")
        .json(json!({ "matching": {} }))
        .await
        .assert_not_found();
    // Keys and matching together are ambiguous.
    app.post("/admin/posts/actions/publish_selected")
        .json(json!({ "keys": [plain.id], "matching": {} }))
        .await
        .assert_unprocessable();
    app.post("/admin/posts/actions/publish_selected")
        .json(json!({ "matching": "all" }))
        .await
        .assert_unprocessable();
    assert_eq!(status_of(&plain).await?, "draft");

    Ok(())
}

#[laravel::test]
async fn selecting_all_matching_stays_inside_a_nested_tables_scope(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    let mine = create!(Post {
        title: "Ann's",
        author_id: ann.id
    })
    .await?;
    let theirs = create!(Post {
        title: "Bob's",
        author_id: bob.id
    })
    .await?;

    app.post(format!("/admin/authors/{}/posts/actions/delete_bulk", ann.id))
        .from(&format!("/admin/authors/{}/posts", ann.id))
        .json(json!({ "matching": {} }))
        .await
        .assert_redirect_back();

    app.assert_database_missing("posts", json!({ "id": mine.id })).await;
    app.assert_database_has("posts", json!({ "id": theirs.id })).await;

    Ok(())
}

#[laravel::test]
async fn an_offset_table_counts_what_matches_so_the_client_can_offer_select_all(
    app: Application,
) -> laravel::Result<()> {
    for index in 0..20 {
        post(&format!("Post {index}"), "draft", false).await?;
    }

    let page = app.get("/admin/posts?search=Post").await.assert_inertia();
    page.equals("table.rows.total", 20)
        .has_count("table.rows.data", 15)
        .equals("table.filters.0.value", json!(null));

    Ok(())
}

#[laravel::test]
async fn a_relation_endpoint_only_reaches_the_parents_rows(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    let mine = create!(Post {
        title: "Ann's",
        author_id: ann.id
    })
    .await?;
    let theirs = create!(Post {
        title: "Bob's",
        author_id: bob.id
    })
    .await?;
    let base = format!("/admin/authors/{}/relations/posts/actions", ann.id);

    app.post(format!("{base}/delete_bulk"))
        .json(json!({ "keys": [theirs.id] }))
        .await
        .assert_not_found();
    app.post(format!("{base}/delete_bulk"))
        .from(&format!("/admin/authors/{}/edit", ann.id))
        .json(json!({ "matching": {} }))
        .await
        .assert_redirect_back();

    app.assert_database_missing("posts", json!({ "id": mine.id })).await;
    app.assert_database_has("posts", json!({ "id": theirs.id })).await;
    app.post("/admin/authors/999/relations/posts/actions/delete_bulk")
        .json(json!({ "matching": {} }))
        .await
        .assert_not_found();
    app.post(format!(
        "/admin/authors/{}/relations/nothing/actions/delete_bulk",
        ann.id
    ))
    .json(json!({ "matching": {} }))
    .await
    .assert_not_found();

    Ok(())
}
