//! Kept in its own test binary: the query listener sees every query of the process, so no other test may run alongside.

use std::sync::Mutex;

use app::models::{Post, Tag};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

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
async fn full_text_search_and_cursor_pages_run_the_queries_they_promise(app: Application) -> laravel::Result<()> {
    db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));
    for index in 0..20 {
        create!(Post {
            title: format!("Post {index}")
        })
        .await?;
    }

    // Full-text search is a subquery of the page's own statements: the page and its total, with no `LIKE`
    // over the posts' text.
    queries();
    app.get("/admin/posts?search=post&sort=title").await.assert_ok();
    let searched = queries();
    let full_text = searched.iter().filter(|sql| sql.contains("posts_fts")).count();
    assert_eq!(full_text, 3, "page, total, and the one footer aggregate: {searched:#?}");
    assert!(
        searched
            .iter()
            .all(|sql| !sql.contains("`title` like") && !sql.contains("`body` like")),
        "{searched:#?}"
    );

    // A cursor-paginated table never counts its rows: the page, plus the counts column's grouped query.
    for index in 0..20 {
        create!(Tag {
            name: format!("Cursor {index}")
        })
        .await?;
    }
    queries();
    let page = app.get("/admin/tags?sort=-posts_count").await.assert_inertia();
    let tags_page = queries();
    assert_eq!(selects_from(&tags_page, "tags"), 1, "{tags_page:#?}");
    assert!(
        tags_page.iter().all(|sql| !sql.contains("union all")),
        "a table without summaries or grouping runs no aggregate: {tags_page:#?}"
    );
    assert!(
        tags_page
            .iter()
            .all(|sql| !sql.contains("count(*) as `aggregate` from `tags`")),
        "{tags_page:#?}"
    );
    assert!(
        tags_page.iter().any(|sql| sql.contains("limit 16")),
        "one row more than the page, to know whether another follows: {tags_page:#?}"
    );
    page.equals("table.rows.mode", "cursor");
    let next = page
        .prop("table.rows.nextUrl")
        .and_then(Value::as_str)
        .expect("a next page")
        .to_owned();
    queries();
    app.get(&next).await.assert_ok();
    let second = queries();
    assert_eq!(selects_from(&second, "tags"), 1, "{second:#?}");
    assert!(
        second
            .iter()
            .all(|sql| !sql.contains("count(*) as `aggregate` from `tags`")),
        "{second:#?}"
    );

    Ok(())
}
