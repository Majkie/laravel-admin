//! Kept in its own test binary: the query listener sees every query of the process, so no other test may run alongside.

use std::sync::Mutex;

use app::models::{Post, User};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_admin::tokens::AccessToken;
use serde_json::json;

static QUERIES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn queries() -> Vec<String> {
    std::mem::take(&mut *QUERIES.lock().unwrap())
        .into_iter()
        .map(|sql| sql.to_lowercase())
        .collect()
}

fn of_the_panel(queries: &[String]) -> Vec<&String> {
    queries
        .iter()
        .filter(|sql| !sql.contains("access_tokens") && !sql.contains("`users`"))
        .collect()
}

#[laravel::test]
async fn listing_over_mcp_runs_the_queries_of_the_index(app: Application) -> laravel::Result<()> {
    db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));
    let user = User::factory().create().await?;
    let secret = AccessToken::issue(user.id, "Claude").create().await?.plain_text;
    for index in 0..12 {
        create!(Post {
            title: format!("Post {index}")
        })
        .await?;
    }

    app.get("/admin/posts").await.assert_ok();
    queries();
    app.get("/admin/posts?search=Post&sort=title").await.assert_ok();
    let ui = queries();

    let call = |arguments| {
        app.post("/admin/mcp")
            .header("Authorization", format!("Bearer {secret}"))
            .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "list_records", "arguments": arguments } }))
    };
    call(json!({ "resource": "posts" })).await.assert_ok();
    queries();
    let response = call(json!({ "resource": "posts", "search": "Post", "sort": "title" })).await;
    response.assert_ok();
    assert_eq!(response.json()["result"]["isError"], false);
    let mcp = queries();

    assert!(
        of_the_panel(&mcp).len() <= of_the_panel(&ui).len(),
        "mcp ran {:#?}\nui ran {:#?}",
        of_the_panel(&mcp),
        of_the_panel(&ui)
    );

    let described = app
        .post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "describe_resource", "arguments": { "resource": "posts" } } }))
        .await;
    described.assert_ok();
    queries();
    let again = app
        .post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "describe_resource", "arguments": { "resource": "posts" } } }))
        .await;
    again.assert_ok();
    assert!(of_the_panel(&queries()).is_empty());
    Ok(())
}
