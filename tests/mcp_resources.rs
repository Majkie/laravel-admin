use app::admin::{PostResource, TagInput};
use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, Tag, User};
use laravel::http::Request;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::activity::ActivityEntry;
use laravel_admin::tokens::AccessToken;
use laravel_admin::{
    AdminServiceProvider, AdminUser, Form, Mcp, McpTool, Operation, Relation, Resource, Table, TextColumn, TextInput,
    ToolSchema,
};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

struct Tags;

impl Resource for Tags {
    type Model = Tag;
    type Input = TagInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required().max_length(40))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }

    async fn can_delete(_request: &Request, tag: &Tag) -> laravel::Result<bool> {
        Ok(tag.name != "locked")
    }

    async fn can_update(_request: &Request, tag: &Tag) -> laravel::Result<bool> {
        Ok(tag.name != "frozen")
    }

    fn relations() -> Vec<Relation> {
        vec![Relation::belongs_to_many::<PostResource, _>(Tag::posts)]
    }

    fn mcp(mcp: Mcp) -> Mcp {
        mcp.allow_destructive()
    }
}

struct Hidden;

impl Resource for Hidden {
    type Model = Tag;
    type Input = TagInput;

    fn slug() -> String {
        "hidden-tags".into()
    }

    fn form(form: Form) -> Form {
        Tags::form(form)
    }

    fn table(table: Table) -> Table {
        Tags::table(table)
    }

    fn mcp(mcp: Mcp) -> Mcp {
        mcp.disabled()
    }
}

struct Browse;

impl Resource for Browse {
    type Model = Tag;
    type Input = TagInput;

    fn slug() -> String {
        "browse-tags".into()
    }

    fn form(form: Form) -> Form {
        Tags::form(form)
    }

    fn table(table: Table) -> Table {
        Tags::table(table)
    }

    fn mcp(mcp: Mcp) -> Mcp {
        mcp.only([Operation::List, Operation::Get])
    }
}

#[laravel::input]
#[validate(anyone)]
struct Greeting {
    #[validate(required, max_length(10))]
    name: String,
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
                    .resource::<PostResource>()
                    .resource::<Tags>()
                    .resource::<Hidden>()
                    .resource::<Browse>()
                    .mcp_tool(
                        McpTool::make("greet")
                            .description("Greets someone by name.")
                            .read_only()
                            .input::<Greeting>()
                            .schema(ToolSchema::object().string("name", "Who to greet").required(["name"]))
                            .handler(|cx, input| async move {
                                let owner = cx.user().await?.map(|user| user.name);
                                Ok(json!({ "greeting": format!("Hello {}", input.name), "owner": owner }))
                            }),
                    )
                    .mcp_tool(
                        McpTool::make("count_tags")
                            .description("Counts tags.")
                            .handler(|_, _| async { Ok(json!({ "count": Tag::query().count().await? })) }),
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

async fn token(read_only: bool) -> laravel::Result<String> {
    let user = User::factory().create().await?;
    let issue = AccessToken::issue(user.id, "Claude");
    let issue = if read_only { issue.read_only() } else { issue };
    Ok(issue.create().await?.plain_text)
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

fn tool_names(reply: &Value) -> Vec<String> {
    reply["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test(app = create_app)]
async fn a_resource_can_opt_out_or_limit_its_operations(app: Application) -> laravel::Result<()> {
    let secret = token(false).await?;

    let listed = call(&app, &secret, "list_resources", json!({})).await;
    let resources = listed["structuredContent"]["resources"].as_array().unwrap().clone();
    let slugs: Vec<&str> = resources
        .iter()
        .map(|resource| resource["resource"].as_str().unwrap())
        .collect();
    assert!(slugs.contains(&"tags") && slugs.contains(&"browse-tags"));
    assert!(!slugs.contains(&"hidden-tags"));
    let browse = resources
        .iter()
        .find(|resource| resource["resource"] == "browse-tags")
        .unwrap();
    assert_eq!(browse["operations"], json!(["list", "get"]));

    let hidden = call(&app, &secret, "list_records", json!({ "resource": "hidden-tags" })).await;
    assert_eq!(hidden["structuredContent"]["error"], "unknown_resource");

    let create = call(
        &app,
        &secret,
        "create_record",
        json!({ "resource": "browse-tags", "data": { "name": "x" } }),
    )
    .await;
    assert_eq!(create["structuredContent"]["error"], "operation_not_available");
    assert_eq!(Tag::query().count().await?, 0);
    Ok(())
}

#[laravel::test(app = create_app)]
async fn a_resource_that_allows_destructive_operations_can_delete(app: Application) -> laravel::Result<()> {
    let secret = token(false).await?;
    assert!(tool_names(&rpc(&app, &secret, "tools/list", json!({})).await).contains(&"delete_record".to_owned()));
    let doomed = create!(Tag { name: "doomed" }).await?;
    let locked = create!(Tag { name: "locked" }).await?;

    let result = call(
        &app,
        &secret,
        "delete_record",
        json!({ "resource": "tags", "key": doomed.id }),
    )
    .await;
    assert_eq!(result["isError"], false, "{result}");
    assert!(Tag::find(doomed.id).await?.is_none());

    let denied = call(
        &app,
        &secret,
        "delete_record",
        json!({ "resource": "tags", "key": locked.id }),
    )
    .await;
    assert_eq!(denied["isError"], true);
    assert_eq!(denied["structuredContent"]["error"], "forbidden");
    assert!(Tag::find(locked.id).await?.is_some());

    let entries = ActivityEntry::query().get().await?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].resource, "tags");
    Ok(())
}

#[laravel::test(app = create_app)]
async fn policies_and_validation_apply_to_updates(app: Application) -> laravel::Result<()> {
    let secret = token(false).await?;
    let frozen = create!(Tag { name: "frozen" }).await?;
    let open = create!(Tag { name: "open" }).await?;

    let denied = call(
        &app,
        &secret,
        "update_record",
        json!({ "resource": "tags", "key": frozen.id, "data": { "name": "thawed" } }),
    )
    .await;
    assert_eq!(denied["structuredContent"]["error"], "forbidden");
    assert_eq!(Tag::find_or_fail(frozen.id).await?.name, "frozen");

    let invalid = call(
        &app,
        &secret,
        "update_record",
        json!({ "resource": "tags", "key": open.id, "data": { "name": "x".repeat(41) } }),
    )
    .await;
    assert_eq!(invalid["structuredContent"]["error"], "validation_failed");
    assert!(invalid["structuredContent"]["fields"]["name"].is_array());
    assert_eq!(Tag::find_or_fail(open.id).await?.name, "open");

    let described = call(&app, &secret, "describe_resource", json!({ "resource": "tags" })).await;
    let name = &described["structuredContent"]["createSchema"]["properties"]["name"];
    assert_eq!(name["type"], "string");
    assert_eq!(name["maxLength"], 40);
    Ok(())
}

#[laravel::test(app = create_app)]
async fn it_attaches_and_detaches_related_records(app: Application) -> laravel::Result<()> {
    let secret = token(false).await?;
    let tag = create!(Tag { name: "rust" }).await?;
    let first = create!(Post { title: "One" }).await?;
    let second = create!(Post { title: "Two" }).await?;

    let described = call(&app, &secret, "describe_resource", json!({ "resource": "tags" })).await;
    assert_eq!(described["structuredContent"]["relations"][0]["name"], "posts");

    let attached = call(
        &app,
        &secret,
        "attach_records",
        json!({ "resource": "tags", "key": tag.id, "relation": "posts", "ids": [first.id, second.id] }),
    )
    .await;
    assert_eq!(attached["isError"], false, "{attached}");
    assert_eq!(tag.posts().get().await?.len(), 2);

    let detached = call(
        &app,
        &secret,
        "detach_records",
        json!({ "resource": "tags", "key": tag.id, "relation": "posts", "ids": [first.id] }),
    )
    .await;
    assert_eq!(detached["isError"], false, "{detached}");
    assert_eq!(tag.posts().get().await?.len(), 1);

    let unknown = call(
        &app,
        &secret,
        "attach_records",
        json!({ "resource": "tags", "key": tag.id, "relation": "nope", "ids": [1] }),
    )
    .await;
    assert_eq!(unknown["structuredContent"]["error"], "unknown_relation");

    let operations: Vec<String> = ActivityEntry::query()
        .get()
        .await?
        .into_iter()
        .map(|entry| entry.operation)
        .collect();
    assert_eq!(operations, ["attach", "detach"]);
    Ok(())
}

#[laravel::test(app = create_app)]
async fn read_only_tokens_cannot_detach_or_attach(app: Application) -> laravel::Result<()> {
    let secret = token(true).await?;
    let tag = create!(Tag { name: "rust" }).await?;
    let reply = rpc(&app, &secret, "tools/call", json!({ "name": "attach_records", "arguments": { "resource": "tags", "key": tag.id, "relation": "posts", "ids": [1] } })).await;
    assert!(reply["error"].is_object());
    Ok(())
}

#[laravel::test(app = create_app)]
async fn writes_are_audited_with_the_token(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let issued = AccessToken::issue(user.id, "Claude").create().await?;

    let created = call(
        &app,
        &issued.plain_text,
        "create_record",
        json!({ "resource": "tags", "data": { "name": "audited" } }),
    )
    .await;
    assert_eq!(created["isError"], false, "{created}");

    let entry = ActivityEntry::query().first().await?.unwrap();
    assert_eq!(entry.resource, "tags");
    assert_eq!(entry.operation, "create");
    assert!(entry.record_key.is_some());
    assert_eq!(entry.source, "mcp");
    assert_eq!(entry.token_name.as_deref(), Some("Claude"));
    Ok(())
}

#[laravel::test(app = create_app)]
async fn custom_tools_are_listed_validated_and_run_as_the_token_owner(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let secret = AccessToken::issue(user.id, "Claude").create().await?.plain_text;
    let reader = AccessToken::issue(user.id, "Reader")
        .read_only()
        .create()
        .await?
        .plain_text;

    let listed = rpc(&app, &secret, "tools/list", json!({})).await;
    let names = tool_names(&listed);
    assert!(names.contains(&"greet".to_owned()) && names.contains(&"count_tags".to_owned()));
    let greet = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "greet")
        .unwrap();
    assert_eq!(greet["inputSchema"]["properties"]["name"]["type"], "string");

    let reader_names = tool_names(&rpc(&app, &reader, "tools/list", json!({})).await);
    assert!(reader_names.contains(&"greet".to_owned()) && !reader_names.contains(&"count_tags".to_owned()));

    let result = call(&app, &secret, "greet", json!({ "name": "Ada" })).await;
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(result["structuredContent"]["greeting"], "Hello Ada");
    assert_eq!(result["structuredContent"]["owner"], user.name);

    let invalid = call(&app, &secret, "greet", json!({ "name": "A very long name indeed" })).await;
    assert_eq!(invalid["isError"], true);
    assert!(invalid["structuredContent"]["fields"]["name"].is_array(), "{invalid}");

    let counted = call(&app, &secret, "count_tags", json!({})).await;
    assert_eq!(counted["structuredContent"]["count"], 0);
    Ok(())
}
