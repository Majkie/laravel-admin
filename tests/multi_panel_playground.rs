use app::models::User;
use laravel::testing::prelude::*;
use laravel_admin::tokens::AccessToken;
use serde_json::json;

fn multi() -> Application {
    app::testing::create_multi()
}

#[laravel::test(app = multi)]
async fn the_playground_portal_runs_next_to_the_admin_panel(app: Application) {
    app.get("/admin")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("admin.id", "admin");
    app.get("/app")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("admin.id", "app")
        .equals("admin.extensions.plugins", json!(["system-info"]));
    app.get("/app/system")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("system.package", "laravel-admin-playground");
    app.get("/admin/system").await.assert_not_found();
    app.get("/app/countries").await.assert_ok();
    app.get("/app/posts").await.assert_not_found();
}

#[laravel::test(app = multi)]
async fn the_plugin_tool_is_served_by_the_portal_mcp_only(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let portal = AccessToken::issue(user.id, "Portal")
        .panel("app")
        .create()
        .await?
        .plain_text;
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "system_info", "arguments": {} } });

    let reply = app
        .post("/app/mcp")
        .header("Authorization", format!("Bearer {portal}"))
        .json(call.clone())
        .await
        .assert_ok()
        .json();
    assert!(reply.to_string().contains("laravel-admin-playground"), "{reply}");
    app.post("/admin/mcp")
        .header("Authorization", format!("Bearer {portal}"))
        .json(call)
        .await
        .assert_unauthorized();
    Ok(())
}
