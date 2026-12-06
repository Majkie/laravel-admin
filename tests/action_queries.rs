//! Kept in its own test binary: the query listener sees every query of the process, so no other test may run alongside.

use std::sync::Mutex;

use app::models::Post;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

static QUERIES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn loads_of_posts() -> usize {
    QUERIES
        .lock()
        .unwrap()
        .iter()
        .filter(|sql| sql.to_lowercase().starts_with("select") && sql.contains("posts"))
        .count()
}

#[laravel::test]
async fn a_bulk_action_loads_its_records_with_one_query(app: Application) -> laravel::Result<()> {
    db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));
    let mut keys = Vec::new();
    for index in 0..6 {
        keys.push(
            create!(Post {
                title: format!("Post {index}")
            })
            .await?
            .id,
        );
    }

    QUERIES.lock().unwrap().clear();
    app.post("/admin/posts/actions/publish_selected")
        .from("/admin/posts")
        .json(json!({ "keys": keys }))
        .await
        .assert_redirect_back();

    assert_eq!(loads_of_posts(), 1, "{:#?}", QUERIES.lock().unwrap());
    app.assert_database_has("posts", json!({ "id": keys[5], "status": "published" }))
        .await;

    Ok(())
}
