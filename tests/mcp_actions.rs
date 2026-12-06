use app::models::{Author, Post, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_admin::activity::ActivityEntry;
use laravel_admin::tokens::AccessToken;
use serde_json::{Value, json};

async fn token() -> laravel::Result<String> {
    let user = User::factory().create().await?;
    Ok(AccessToken::issue(user.id, "Claude").create().await?.plain_text)
}

async fn call(app: &Application, secret: &str, tool: &str, arguments: Value) -> Value {
    let reply = app
        .post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": arguments } }))
        .await
        .assert_ok()
        .json();
    assert!(reply.get("error").is_none(), "{reply}");
    reply["result"].clone()
}

async fn status_of(post: &Post) -> laravel::Result<String> {
    Ok(Post::find_or_fail(post.id).await?.status)
}

#[laravel::test]
async fn it_runs_a_row_action(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let draft = create!(Post {
        title: "Draft",
        status: "draft"
    })
    .await?;

    let result = call(
        &app,
        &secret,
        "run_action",
        json!({ "resource": "posts", "action": "publish", "key": draft.id }),
    )
    .await;
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(status_of(&draft).await?, "published");

    let again = call(
        &app,
        &secret,
        "run_action",
        json!({ "resource": "posts", "action": "publish", "key": draft.id }),
    )
    .await;
    assert_eq!(again["isError"], true);

    let entry = ActivityEntry::query().first().await?.unwrap();
    assert_eq!(entry.resource, "posts");
    Ok(())
}

#[laravel::test]
async fn it_rejects_unknown_actions(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let draft = create!(Post {
        title: "Draft",
        status: "draft"
    })
    .await?;
    let result = call(
        &app,
        &secret,
        "run_action",
        json!({ "resource": "posts", "action": "explode", "key": draft.id }),
    )
    .await;
    assert_eq!(result["isError"], true);
    assert_eq!(result["structuredContent"]["error"], "unknown_action");
    Ok(())
}

#[laravel::test]
async fn it_runs_a_header_action(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let draft = create!(Post {
        title: "Draft",
        status: "draft"
    })
    .await?;
    let result = call(
        &app,
        &secret,
        "run_action",
        json!({ "resource": "posts", "action": "publish_all_drafts" }),
    )
    .await;
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(status_of(&draft).await?, "published");
    Ok(())
}

#[laravel::test]
async fn it_runs_a_bulk_action_on_keys_and_on_a_filter(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let one = create!(Post {
        title: "One",
        status: "draft"
    })
    .await?;
    let two = create!(Post {
        title: "Two",
        status: "draft"
    })
    .await?;
    let three = create!(Post {
        title: "Three",
        status: "draft"
    })
    .await?;

    let result = call(
        &app,
        &secret,
        "run_bulk_action",
        json!({ "resource": "posts", "action": "publish_selected", "keys": [one.id] }),
    )
    .await;
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(status_of(&one).await?, "published");
    assert_eq!(status_of(&two).await?, "draft");

    let result = call(
        &app,
        &secret,
        "run_bulk_action",
        json!({ "resource": "posts", "action": "publish_selected", "matching": { "filters": { "status": "draft" } } }),
    )
    .await;
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(status_of(&two).await?, "published");
    assert_eq!(status_of(&three).await?, "published");

    let neither = call(
        &app,
        &secret,
        "run_bulk_action",
        json!({ "resource": "posts", "action": "publish_selected" }),
    )
    .await;
    assert_eq!(neither["isError"], true);
    Ok(())
}

#[laravel::test]
async fn it_validates_an_action_form(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let post = create!(Post {
        title: "Post",
        status: "draft"
    })
    .await?;
    let author = Author::factory().create().await?;

    let invalid = call(
        &app,
        &secret,
        "run_bulk_action",
        json!({ "resource": "posts", "action": "assign_author", "keys": [post.id], "data": {} }),
    )
    .await;
    assert_eq!(invalid["isError"], true);
    assert!(
        invalid["structuredContent"]["fields"]["author_id"].is_array(),
        "{invalid}"
    );

    let valid = call(&app, &secret, "run_bulk_action", json!({ "resource": "posts", "action": "assign_author", "keys": [post.id], "data": { "author_id": author.id } })).await;
    assert_eq!(valid["isError"], false, "{valid}");
    assert_eq!(Post::find_or_fail(post.id).await?.author_id, Some(author.id));
    Ok(())
}
