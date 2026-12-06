use app::admin::AuthorResource;
use app::http::middleware::HandleInertiaRequests;
use app::models::{Author, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::tokens::AccessToken;
use laravel_admin::{
    AdminServiceProvider, AdminUser, ForceDeleteAction, ForceDeleteBulkAction, Form, Mcp, Resource, RestoreAction,
    RestoreBulkAction, Table, TextColumn, TextInput, TrashedFilter,
};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

struct Open;

#[laravel::input(fills = Author)]
#[validate(anyone)]
struct OpenInput {
    name: String,
    email: String,
}

impl Resource for Open {
    type Model = Author;
    type Input = OpenInput;

    fn slug() -> String {
        "open-authors".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required())
            .field(TextInput::make("email").required())
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("name"))
            .filter(TrashedFilter::make())
            .action(RestoreAction::make())
            .action(ForceDeleteAction::make())
            .bulk_action(RestoreBulkAction::make())
            .bulk_action(ForceDeleteBulkAction::make())
    }

    fn mcp(mcp: Mcp) -> Mcp {
        mcp.allow_destructive()
    }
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
                    .resource::<AuthorResource>()
                    .resource::<Open>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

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

async fn trashed(id: i64) -> bool {
    Author::find(id).await.unwrap().unwrap().deleted_at.is_some()
}

fn actions<'a>(described: &'a Value, name: &str) -> Vec<&'a Value> {
    described["structuredContent"]["actions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|action| action["name"] == name)
        .collect()
}

#[laravel::test(app = create_app)]
async fn describe_lists_trash_actions_and_the_trashed_filter(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let described = call(&app, &secret, "describe_resource", json!({ "resource": "authors" })).await;

    let restore = actions(&described, "restore");
    assert_eq!(restore.len(), 1);
    assert_eq!(restore[0]["destructive"], false);
    assert_eq!(restore[0]["available"], true);
    let force = actions(&described, "force_delete");
    assert_eq!(force[0]["destructive"], true);
    assert_eq!(force[0]["available"], false);
    assert!(actions(&described, "export").is_empty());
    assert!(actions(&described, "import").is_empty());
    let filters = described["structuredContent"]["list"]["filters"].as_array().unwrap();
    assert!(filters.iter().any(|filter| filter["name"] == "trashed"), "{described}");

    let open = call(
        &app,
        &secret,
        "describe_resource",
        json!({ "resource": "open-authors" }),
    )
    .await;
    assert_eq!(actions(&open, "force_delete")[0]["available"], true);

    Ok(())
}

#[laravel::test(app = create_app)]
async fn deleting_trashes_and_list_records_filters_trashed(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    create!(Author {
        name: "Bob",
        email: "bob@example.com"
    })
    .await?;

    let deleted = call(
        &app,
        &secret,
        "delete_record",
        json!({ "resource": "open-authors", "key": ann.id }),
    )
    .await;
    assert_eq!(deleted["isError"], false, "{deleted}");
    assert!(trashed(ann.id).await);

    let names = |listed: &Value| -> Vec<String> {
        listed["structuredContent"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["values"]["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let plain = call(&app, &secret, "list_records", json!({ "resource": "open-authors" })).await;
    assert_eq!(names(&plain), ["Bob"]);
    let only = call(
        &app,
        &secret,
        "list_records",
        json!({ "resource": "open-authors", "filters": { "trashed": "only" } }),
    )
    .await;
    assert_eq!(names(&only), ["Ann"]);
    assert_eq!(only["structuredContent"]["rows"][0]["trashed"], true);

    Ok(())
}

#[laravel::test(app = create_app)]
async fn restore_is_a_normal_action_and_force_delete_needs_destructive(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    let bob = create!(Author {
        name: "Bob",
        email: "bob@example.com"
    })
    .await?;
    for (resource, key) in [("authors", ann.id), ("open-authors", bob.id)] {
        let _ = call(
            &app,
            &secret,
            "delete_record",
            json!({ "resource": resource, "key": key }),
        )
        .await;
    }
    let ann_trashed = trashed(ann.id).await;
    let bob_trashed = trashed(bob.id).await;
    assert!(bob_trashed);

    if ann_trashed {
        let restored = call(
            &app,
            &secret,
            "run_action",
            json!({ "resource": "authors", "action": "restore", "key": ann.id }),
        )
        .await;
        assert_eq!(restored["isError"], false, "{restored}");
        assert!(!trashed(ann.id).await);
    }

    let bulk = call(
        &app,
        &secret,
        "run_bulk_action",
        json!({ "resource": "open-authors", "action": "restore_bulk", "keys": [bob.id] }),
    )
    .await;
    assert_eq!(bulk["isError"], false, "{bulk}");
    assert!(!trashed(bob.id).await);

    let refused = call(
        &app,
        &secret,
        "run_action",
        json!({ "resource": "authors", "action": "force_delete", "key": ann.id }),
    )
    .await;
    assert_eq!(refused["isError"], true);
    assert_eq!(refused["structuredContent"]["error"], "operation_not_available");

    let _ = call(
        &app,
        &secret,
        "delete_record",
        json!({ "resource": "open-authors", "key": bob.id }),
    )
    .await;
    let forced = call(
        &app,
        &secret,
        "run_action",
        json!({ "resource": "open-authors", "action": "force_delete", "key": bob.id }),
    )
    .await;
    assert_eq!(forced["isError"], false, "{forced}");
    assert!(Author::find(bob.id).await?.is_none());

    Ok(())
}

#[laravel::test(app = create_app)]
async fn export_and_import_are_not_available_over_mcp(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    for action in ["export", "import"] {
        let result = call(
            &app,
            &secret,
            "run_action",
            json!({ "resource": "authors", "action": action }),
        )
        .await;
        assert_eq!(result["isError"], true);
        assert_eq!(result["structuredContent"]["error"], "operation_not_available");
    }
    Ok(())
}
