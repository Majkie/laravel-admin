use app::models::{Post, Tag, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_admin::activity::ActivityEntry;
use laravel_admin::tokens::AccessToken;
use serde_json::{Value, json};

async fn token() -> laravel::Result<String> {
    let user = User::factory().create().await?;
    Ok(AccessToken::issue(user.id, "Claude").create().await?.plain_text)
}

async fn rpc(app: &Application, secret: &str, method: &str, params: Value) -> Value {
    app.post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
        .await
        .assert_ok()
        .json()
}

async fn call(app: &Application, secret: &str, tool: &str, arguments: Value) -> Value {
    let reply = rpc(
        app,
        secret,
        "tools/call",
        json!({ "name": tool, "arguments": arguments }),
    )
    .await;
    assert!(reply.get("error").is_none(), "{reply}");
    reply["result"].clone()
}

#[laravel::test]
async fn it_negotiates_the_handshake(app: Application) -> laravel::Result<()> {
    let secret = token().await?;

    let reply = rpc(&app, &secret, "initialize", json!({ "protocolVersion": "2025-06-18" })).await;
    assert_eq!(reply["result"]["protocolVersion"], "2025-06-18");
    assert!(reply["result"]["capabilities"]["tools"].is_object());

    let reply = rpc(&app, &secret, "initialize", json!({ "protocolVersion": "1999-01-01" })).await;
    assert_eq!(reply["result"]["protocolVersion"], "2025-11-25");

    assert_eq!(rpc(&app, &secret, "ping", json!({})).await["result"], json!({}));
    assert_eq!(rpc(&app, &secret, "nope", json!({})).await["error"]["code"], -32601);

    app.post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await
        .assert_status(202);

    app.get("/admin/mcp").await.assert_status(405);
    Ok(())
}

#[laravel::test]
async fn it_requires_a_token(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/admin/mcp")
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        .await;
    response.assert_unauthorized();
    assert!(response.header("www-authenticate").is_some());
    app.post("/admin/mcp")
        .header("Authorization", "Bearer lpa_wrong")
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        .await
        .assert_unauthorized();
    Ok(())
}

#[laravel::test]
async fn it_lists_the_generic_tools_and_filters_by_token(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let full = AccessToken::issue(user.id, "Full").create().await?.plain_text;
    let reader = AccessToken::issue(user.id, "Reader")
        .read_only()
        .create()
        .await?
        .plain_text;

    let names = |reply: &Value| -> Vec<String> {
        reply["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let all = names(&rpc(&app, &full, "tools/list", json!({})).await);
    for tool in [
        "list_resources",
        "describe_resource",
        "list_records",
        "get_record",
        "create_record",
        "update_record",
        "run_action",
    ] {
        assert!(all.contains(&tool.to_owned()), "{tool} in {all:?}");
    }
    assert!(!all.contains(&"delete_record".to_owned()));

    let read = names(&rpc(&app, &reader, "tools/list", json!({})).await);
    assert!(read.contains(&"list_records".to_owned()));
    assert!(!read.contains(&"create_record".to_owned()));

    let denied = rpc(
        &app,
        &reader,
        "tools/call",
        json!({ "name": "create_record", "arguments": {} }),
    )
    .await;
    assert_eq!(denied["error"]["code"], -32602);
    Ok(())
}

#[laravel::test]
async fn it_limits_a_token_to_its_resources(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let secret = AccessToken::issue(user.id, "Tags only")
        .resources(["tags"])
        .create()
        .await?
        .plain_text;

    let listed = call(&app, &secret, "list_resources", json!({})).await;
    let slugs: Vec<&str> = listed["structuredContent"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|resource| resource["resource"].as_str().unwrap())
        .collect();
    assert_eq!(slugs, ["tags"]);

    let result = call(&app, &secret, "list_records", json!({ "resource": "posts" })).await;
    assert_eq!(result["isError"], true);
    assert_eq!(result["structuredContent"]["error"], "unknown_resource");
    Ok(())
}

#[laravel::test]
async fn it_describes_a_resource(app: Application) -> laravel::Result<()> {
    let secret = token().await?;

    let result = call(&app, &secret, "describe_resource", json!({ "resource": "posts" })).await;
    let described = &result["structuredContent"];
    assert_eq!(described["resource"], "posts");
    assert!(described["createSchema"]["properties"]["title"].is_object());
    assert!(
        described["createSchema"]["required"]
            .as_array()
            .unwrap()
            .contains(&json!("title"))
    );
    assert!(!described["list"]["columns"].as_array().unwrap().is_empty());
    assert!(
        described["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["name"] == "publish")
    );
    Ok(())
}

#[laravel::test]
async fn it_lists_and_gets_records(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let first = create!(Post {
        title: "Alpha",
        status: "draft"
    })
    .await?;
    create!(Post {
        title: "Beta",
        status: "published"
    })
    .await?;

    let result = call(&app, &secret, "list_records", json!({ "resource": "posts" })).await;
    assert_eq!(result["structuredContent"]["rows"].as_array().unwrap().len(), 2);

    let result = call(
        &app,
        &secret,
        "list_records",
        json!({ "resource": "posts", "search": "Alpha" }),
    )
    .await;
    assert_eq!(result["structuredContent"]["rows"].as_array().unwrap().len(), 1);

    let result = call(
        &app,
        &secret,
        "get_record",
        json!({ "resource": "posts", "key": first.id }),
    )
    .await;
    assert_eq!(result["structuredContent"]["values"]["title"], "Alpha");

    let result = call(
        &app,
        &secret,
        "get_record",
        json!({ "resource": "posts", "key": 99999 }),
    )
    .await;
    assert_eq!(result["isError"], true);
    assert_eq!(result["structuredContent"]["error"], "not_found");
    Ok(())
}

#[laravel::test]
async fn it_creates_and_updates_with_the_ui_validation(app: Application) -> laravel::Result<()> {
    let secret = token().await?;

    let invalid = call(
        &app,
        &secret,
        "create_record",
        json!({ "resource": "posts", "data": { "title": "", "status": "draft" } }),
    )
    .await;
    assert_eq!(invalid["isError"], true);
    assert_eq!(invalid["structuredContent"]["error"], "validation_failed");
    assert!(invalid["structuredContent"]["fields"]["title"].is_array());
    assert_eq!(Post::query().count().await?, 0);

    let created = call(
        &app,
        &secret,
        "create_record",
        json!({ "resource": "posts", "data": { "title": "Hello", "status": "draft" } }),
    )
    .await;
    assert_eq!(created["isError"], false, "{created}");
    let key = created["structuredContent"]["record"]["key"].clone();
    assert_eq!(Post::query().count().await?, 1);

    let updated = call(
        &app,
        &secret,
        "update_record",
        json!({ "resource": "posts", "key": key, "data": { "title": "Renamed" } }),
    )
    .await;
    assert_eq!(updated["isError"], false, "{updated}");
    assert_eq!(Post::query().first().await?.unwrap().title, "Renamed");

    let entries = ActivityEntry::query().get().await?;
    assert_eq!(entries.len(), 2);
    Ok(())
}

#[laravel::test]
async fn it_blocks_writes_for_a_read_only_token(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let secret = AccessToken::issue(user.id, "Reader")
        .read_only()
        .create()
        .await?
        .plain_text;
    let reply = rpc(
        &app,
        &secret,
        "tools/call",
        json!({ "name": "create_record", "arguments": { "resource": "posts", "data": { "title": "x" } } }),
    )
    .await;
    assert!(reply["error"].is_object());
    assert_eq!(Post::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn it_keeps_destructive_operations_off_by_default(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let post = create!(Post {
        title: "Keep",
        status: "draft"
    })
    .await?;
    let reply = rpc(
        &app,
        &secret,
        "tools/call",
        json!({ "name": "delete_record", "arguments": { "resource": "posts", "key": post.id } }),
    )
    .await;
    assert!(reply["error"].is_object());
    assert_eq!(Post::query().count().await?, 1);
    let _ = Tag::query().count().await?;
    Ok(())
}
