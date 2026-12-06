//! Kept in its own test binary: the query listener sees every query of the process, so no other test may run alongside.

use std::sync::Mutex;

use app::models::{Author, Post, Tag};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;

static QUERIES: Mutex<Vec<String>> = Mutex::new(Vec::new());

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

async fn post_with(tags: usize) -> laravel::Result<Post> {
    let author = create!(Author {
        name: format!("Author of {tags}"),
        email: format!("a{tags}@example.com")
    })
    .await?;
    let post = create!(Post {
        title: format!("Post with {tags}"),
        author_id: author.id
    })
    .await?;
    for index in 0..tags {
        let tag = create!(Tag {
            name: format!("tag-{tags}-{index}")
        })
        .await?;
        post.tags().attach(&tag).await?;
    }
    Ok(post)
}

#[laravel::test]
async fn the_view_page_eager_loads_relations_without_n_plus_one(app: Application) -> laravel::Result<()> {
    db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));
    let small = post_with(1).await?;
    let large = post_with(8).await?;

    queries();
    app.get(format!("/admin/posts/{}", small.id)).await.assert_ok();
    let few = queries();
    app.get(format!("/admin/posts/{}", large.id)).await.assert_ok();
    let many = queries();

    assert_eq!(selects_from(&many, "authors"), 1, "{many:#?}");
    assert_eq!(selects_from(&many, "tags"), 1, "{many:#?}");
    assert_eq!(few.len(), many.len(), "{few:#?}\n{many:#?}");

    Ok(())
}
