//! Kept in its own test binary: the query listener sees every query of the process, so no other test may run alongside.

use std::sync::Mutex;

use app::models::{Author, Post, Tag};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;

static QUERIES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The queries run since the last call, lowercased.
fn queries() -> Vec<String> {
    std::mem::take(&mut *QUERIES.lock().unwrap())
        .into_iter()
        .map(|sql| sql.to_lowercase())
        .collect()
}

fn selects_from(queries: &[String], table: &str) -> usize {
    queries
        .iter()
        .filter(|sql| sql.starts_with("select") && sql.contains(&format!("from `{table}`")))
        .count()
}

#[laravel::test]
async fn reloads_only_run_the_queries_of_the_props_they_ask_for(app: Application) -> laravel::Result<()> {
    db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    for index in 0..20 {
        create!(Post {
            title: format!("Post {index}"),
            author_id: ann.id
        })
        .await?;
    }

    // The index loads its rows and filter options once, and the navigation badge counts drafts; the
    // deferred widgets request only counts, and skips the navigation.
    queries();
    let page = app.get("/admin/posts").await.assert_inertia();
    let initial = queries();
    assert_eq!(
        initial.len(),
        6,
        "navigation badge, total, page, authors column, tags column, footer aggregate: {initial:#?}"
    );
    // The footer summary adds one aggregate query. The tags of all 15 rows load with one query, and the author filter lists no options.
    assert_eq!(selects_from(&initial, "post_tag"), 1, "{initial:#?}");
    assert_eq!(selects_from(&initial, "authors"), 1, "{initial:#?}");
    page.load_deferred_props().await;
    let deferred = queries();
    assert_eq!(deferred.len(), 2, "{deferred:#?}");
    assert!(
        deferred.iter().all(|sql| sql.starts_with("select count(*)")),
        "{deferred:#?}"
    );

    // The dashboard counts every resource on the page, and builds its widgets in the deferred request.
    let page = app.get("/admin").await.assert_inertia();
    let initial = queries();
    assert_eq!(
        initial.len(),
        5,
        "navigation badge and one count per resource card (posts, authors, tags, products): {initial:#?}"
    );
    page.load_deferred_props().await;
    let deferred = queries();
    assert_eq!(selects_from(&deferred, "authors"), 1, "{deferred:#?}");
    assert_eq!(
        selects_from(&deferred, "posts"),
        6,
        "the stats widget's status groups and per-day series, the status mix, the daily status chart, and the latest posts' count and rows: {deferred:#?}"
    );
    assert_eq!(
        deferred.len(),
        7,
        "those six and the stats widget's authors count: {deferred:#?}"
    );

    // A relation's table does not offer a filter on the author it already belongs to.
    let page = app
        .get(format!("/admin/authors/{}/edit", ann.id))
        .await
        .assert_inertia();
    let initial = queries();
    assert_eq!(
        initial.len(),
        6,
        "author, navigation badge, relation total, relation page, tags column, footer aggregate; the owner is not looked up again: {initial:#?}"
    );
    page.reload_only(&["relations"]).await;
    let reloaded = queries();
    assert_eq!(
        reloaded.len(),
        5,
        "owner, relation total, relation page, tags column, footer aggregate: {reloaded:#?}"
    );
    assert!(
        reloaded.iter().all(|sql| !sql.contains("order by `name`")),
        "no author options: {reloaded:#?}"
    );

    // An options search reads only the key and label, in one query with a limit.
    queries();
    app.get("/admin/posts/options/tags?search=ru").await.assert_ok();
    let searched = queries();
    assert_eq!(searched.len(), 1, "{searched:#?}");
    assert!(
        searched[0].starts_with("select `id`, `name` from `tags` where `name` like ?"),
        "{searched:#?}"
    );
    assert!(searched[0].ends_with("limit 26"), "{searched:#?}");

    // A form's selected labels load with one query each, whatever the number of rows.
    let tags: Vec<_> = (0..3)
        .map(|index| {
            create!(Tag {
                name: format!("Tag {index}")
            })
        })
        .collect();
    let mut linked = Vec::new();
    for tag in tags {
        linked.push(tag.await?);
    }
    let post = Post::query().first().await?.expect("a post exists");
    for tag in &linked {
        post.tags().attach(tag).await?;
    }
    app.get(format!("/admin/posts/{}/edit", post.id)).await.assert_inertia();
    let edit = queries();
    assert_eq!(selects_from(&edit, "tags"), 1, "{edit:#?}");
    assert_eq!(selects_from(&edit, "post_tag"), 1, "{edit:#?}");
    assert_eq!(selects_from(&edit, "authors"), 1, "{edit:#?}");

    Ok(())
}
