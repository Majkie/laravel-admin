use app::models::{Post, Team, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_admin::activity::ActivityEntry;
use laravel_admin::tokens::AccessToken;
use serde_json::{Value, json};

struct World {
    secret: String,
    acme_post: Post,
    globex_post: Post,
    acme: Team,
}

async fn team(name: &str, slug: &str, members: &[&User]) -> laravel::Result<Team> {
    let team = create!(Team { name, slug }).await?;
    for member in members {
        team.users().attach(*member).await?;
    }
    Ok(team)
}

async fn world() -> laravel::Result<World> {
    let alice = User::factory().create().await?;
    let bob = User::factory().create().await?;
    let acme = team("Acme", "acme", &[&alice]).await?;
    let globex = team("Globex", "globex", &[&bob]).await?;
    let acme_post = create!(Post {
        title: "Acme post",
        team_id: acme.id
    })
    .await?;
    let globex_post = create!(Post {
        title: "Globex post",
        team_id: globex.id
    })
    .await?;
    let secret = AccessToken::issue(alice.id, "Claude").create().await?.plain_text;
    Ok(World {
        secret,
        acme_post,
        globex_post,
        acme,
    })
}

async fn call_at(app: &Application, url: &str, secret: &str, tool: &str, arguments: Value) -> Value {
    let reply = app
        .post(url)
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": arguments } }))
        .await
        .assert_ok()
        .json();
    assert!(reply.get("error").is_none(), "{reply}");
    reply["result"].clone()
}

#[laravel::test(app = app::testing::create_tenant)]
async fn the_tenant_comes_from_the_url_or_the_argument(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let by_argument = call_at(
        &app,
        "/admin/mcp",
        &world.secret,
        "list_records",
        json!({ "resource": "posts", "tenant": "acme" }),
    )
    .await;
    let rows = by_argument["structuredContent"]["rows"].as_array().unwrap().clone();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["key"], world.acme_post.id.to_string());

    let by_url = call_at(
        &app,
        "/admin/acme/mcp",
        &world.secret,
        "list_records",
        json!({ "resource": "posts" }),
    )
    .await;
    assert_eq!(by_url["structuredContent"]["rows"].as_array().unwrap().len(), 1);

    let missing = call_at(
        &app,
        "/admin/mcp",
        &world.secret,
        "list_records",
        json!({ "resource": "posts" }),
    )
    .await;
    assert_eq!(missing["isError"], true);
    assert_eq!(missing["structuredContent"]["error"], "tenant_required");

    let listed = app
        .post("/admin/mcp")
        .header("Authorization", format!("Bearer {}", world.secret))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .await
        .json();
    let list_records = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "list_records")
        .unwrap();
    assert!(list_records["inputSchema"]["properties"]["tenant"].is_object());
    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn other_tenants_are_out_of_reach(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let foreign = call_at(
        &app,
        "/admin/mcp",
        &world.secret,
        "list_records",
        json!({ "resource": "posts", "tenant": "globex" }),
    )
    .await;
    assert_eq!(foreign["isError"], true);
    assert_eq!(foreign["structuredContent"]["error"], "not_found");

    let record = call_at(
        &app,
        "/admin/mcp",
        &world.secret,
        "get_record",
        json!({ "resource": "posts", "tenant": "acme", "key": world.globex_post.id }),
    )
    .await;
    assert_eq!(record["structuredContent"]["error"], "not_found");

    let update = call_at(&app, "/admin/mcp", &world.secret, "update_record", json!({ "resource": "posts", "tenant": "acme", "key": world.globex_post.id, "data": { "title": "Hijacked", "status": "draft" } })).await;
    assert_eq!(update["isError"], true);
    assert_eq!(Post::find_or_fail(world.globex_post.id).await?.title, "Globex post");
    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn created_records_belong_to_the_tenant_and_the_audit_names_it(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let created = call_at(
        &app,
        "/admin/acme/mcp",
        &world.secret,
        "create_record",
        json!({ "resource": "posts", "data": { "title": "Fresh", "status": "draft" } }),
    )
    .await;
    assert_eq!(created["isError"], false, "{created}");
    let key: i64 = created["structuredContent"]["record"]["key"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(Post::find_or_fail(key).await?.team_id, Some(world.acme.id));

    let entry = ActivityEntry::query().first().await?.unwrap();
    assert_eq!(entry.tenant.as_deref(), Some(world.acme.id.to_string().as_str()));
    Ok(())
}
