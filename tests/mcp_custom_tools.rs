use app::http::middleware::HandleInertiaRequests;
use app::models::User;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::tokens::AccessToken;
use laravel_admin::{AdminServiceProvider, AdminUser, McpTool, ToolSchema};
use serde::Deserialize;
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

#[derive(Deserialize)]
struct Roll {
    sides: i64,
    label: Option<String>,
}

fn create_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| {
                panel
                    .guest()
                    .user(|request| async move {
                        let user: Option<User> = request.user().await?;
                        Ok(user.map(|user| AdminUser::new(user.name).id(user.id)))
                    })
                    .mcp_user::<User>()
                    .mcp_tool(
                        McpTool::make("roll")
                            .description("Rolls a die.")
                            .read_only()
                            .schema(
                                ToolSchema::object()
                                    .integer("sides", "How many sides")
                                    .one_of("label", ["fair", "loaded"], "Which die")
                                    .required(["sides"]),
                            )
                            .typed_handler(|_, roll: Roll| async move {
                                Ok(json!({ "sides": roll.sides, "label": roll.label }))
                            }),
                    )
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

async fn call(app: &Application, secret: &str, arguments: Value) -> Value {
    app.post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "roll", "arguments": arguments } }))
        .await
        .assert_ok()
        .json()["result"]
        .clone()
}

#[laravel::test(app = create_app)]
async fn the_schema_alone_validates_and_types_the_input(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let secret = AccessToken::issue(user.id, "Claude").create().await?.plain_text;

    let ok = call(&app, &secret, json!({ "sides": 6, "label": "fair" })).await;
    assert_eq!(ok["isError"], false, "{ok}");
    assert_eq!(ok["structuredContent"], json!({ "sides": 6, "label": "fair" }));

    let missing = call(&app, &secret, json!({})).await;
    assert_eq!(missing["structuredContent"]["error"], "validation_failed");
    assert!(missing["structuredContent"]["fields"]["sides"].is_array());

    let wrong_type = call(&app, &secret, json!({ "sides": "six" })).await;
    assert!(wrong_type["structuredContent"]["fields"]["sides"].is_array());

    let wrong_option = call(&app, &secret, json!({ "sides": 6, "label": "cursed" })).await;
    assert!(wrong_option["structuredContent"]["fields"]["label"].is_array());
    Ok(())
}
