use std::time::Duration;

use app::admin::{PostResource, TagInput};
use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, Tag, Team, User};
use laravel::broadcast;
use laravel::http::Request;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::tokens::AccessToken;
use laravel_admin::{
    AdminServiceProvider, AdminUser, Form, LiveUpdates, Mcp, Panel, Relation, Resource, Table, TextColumn, TextInput,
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

    fn relations() -> Vec<Relation> {
        vec![Relation::belongs_to_many::<PostResource, _>(Tag::posts)]
    }

    fn mcp(mcp: Mcp) -> Mcp {
        mcp.allow_destructive()
    }
}

struct Plain;

impl Resource for Plain {
    type Model = Tag;
    type Input = TagInput;

    fn slug() -> String {
        "plain".into()
    }

    fn form(form: Form) -> Form {
        Tags::form(form)
    }

    fn table(table: Table) -> Table {
        Tags::table(table)
    }
}

struct Vault;

impl Resource for Vault {
    type Model = Tag;
    type Input = TagInput;

    fn slug() -> String {
        "vault".into()
    }

    fn form(form: Form) -> Form {
        Tags::form(form)
    }

    fn table(table: Table) -> Table {
        Tags::table(table)
    }

    async fn can_view_any(request: &Request) -> laravel::Result<bool> {
        let user: Option<User> = request.user().await?;
        Ok(user.is_some_and(|user| user.name == "Admin"))
    }

    async fn can_view(_request: &Request, tag: &Tag) -> laravel::Result<bool> {
        Ok(tag.name != "classified")
    }
}

fn configure(panel: Panel) -> Panel {
    panel.guest().user(|request| async move {
        let user: Option<User> = request.user().await?;
        Ok(user.map(|user| AdminUser::new(user.name).id(user.id)))
    })
}

fn builder(connection: &'static str, configure: impl Fn(Panel) -> Panel + Send + Sync + 'static) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("BROADCAST_CONNECTION", connection),
            ("REVERB_APP_ID", "test-app"),
            ("REVERB_APP_KEY", "test-key"),
            ("REVERB_APP_SECRET", "test-secret"),
            ("REVERB_HOST", "localhost"),
            ("REVERB_PORT", "8080"),
            ("REVERB_SCHEME", "http"),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(configure));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

fn resources(panel: Panel) -> Panel {
    configure(panel)
        .mcp_user::<User>()
        .resource::<PostResource>()
        .resource::<Tags>()
        .resource::<Vault>()
}

fn live() -> Application {
    builder("reverb", |panel| resources(panel).live())
}

fn off() -> Application {
    builder("reverb", resources)
}

fn polling() -> Application {
    builder("log", |panel| {
        resources(panel).live_with(|live| live.polling(Duration::from_secs(10)))
    })
}

fn without_presence() -> Application {
    builder("reverb", |panel| {
        resources(panel).live_with(|live| live.without_polling().without_presence())
    })
}

fn tenants() -> Application {
    builder("reverb", |panel| {
        configure(panel).tenant::<Team>().live().resource::<Plain>()
    })
}

fn changes(broadcasts: &broadcast::BroadcastFake) -> Vec<broadcast::Broadcasted> {
    broadcasts.broadcast_named("resource.changed")
}

async fn admin_user() -> laravel::Result<User> {
    User::factory().state(|user, _| user.name("Admin")).create().await
}

async fn authorize(app: &Application, user: &User, channel: &str) -> laravel::testing::TestResponse {
    app.post("/admin/broadcasting/auth")
        .acting_as(user)
        .json(json!({ "socket_id": "1234.5678", "channel_name": channel }))
        .await
}

async fn token() -> laravel::Result<String> {
    let user = User::factory().create().await?;
    Ok(AccessToken::issue(user.id, "Claude").create().await?.plain_text)
}

async fn call(app: &Application, secret: &str, tool: &str, arguments: Value) -> Value {
    app.post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        }))
        .await
        .assert_ok()
        .json()["result"]
        .clone()
}

#[laravel::test(app = live)]
async fn storing_updating_and_deleting_publish_the_record_on_the_resources_channel(
    app: Application,
) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();

    app.post("/admin/tags")
        .header("X-Socket-ID", "123.456")
        .json(json!({ "name": "Rust" }))
        .await;
    let tag = Tag::query().first().await?.expect("the tag is stored");
    let id = tag.id.to_string();
    app.put(format!("/admin/tags/{id}"))
        .json(json!({ "name": "Rustacean" }))
        .await;
    app.delete(format!("/admin/tags/{id}")).await;

    let sent = changes(&broadcasts);
    assert_eq!(sent.len(), 3);
    for (record, op) in sent.iter().zip(["created", "updated", "deleted"]) {
        assert_eq!(record.channels, ["private-laravel-admin.live.tags"]);
        assert_eq!(record.payload, json!({ "resource": "tags", "key": id, "op": op }));
    }
    assert_eq!(sent[0].socket.as_deref(), Some("123.456"));
    assert_eq!(sent[1].socket, None);

    Ok(())
}

#[laravel::test(app = live)]
async fn a_bulk_action_publishes_one_changed_event_however_many_rows_it_touches(
    app: Application,
) -> laravel::Result<()> {
    let first = create!(Post { title: "One" }).await?;
    let second = create!(Post { title: "Two" }).await?;
    let third = create!(Post { title: "Three" }).await?;
    let broadcasts = broadcast::fake();

    app.post("/admin/posts/actions/delete_bulk")
        .json(json!({ "keys": [first.id, second.id, third.id] }))
        .await;

    app.assert_database_count("posts", 0).await;
    let sent = changes(&broadcasts);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].channels, ["private-laravel-admin.live.posts"]);
    assert_eq!(
        sent[0].payload,
        json!({ "resource": "posts", "key": null, "op": "changed" })
    );

    Ok(())
}

#[laravel::test(app = live)]
async fn a_relation_manager_write_publishes_for_the_related_resource_and_the_owner(
    app: Application,
) -> laravel::Result<()> {
    let tag = create!(Tag { name: "Rust" }).await?;
    let post = create!(Post { title: "Linked" }).await?;
    post.tags().attach(&tag).await?;
    let broadcasts = broadcast::fake();

    app.post(format!("/admin/tags/{}/relations/posts/actions/detach", tag.id))
        .json(json!({ "keys": [post.id] }))
        .await;

    let sent = changes(&broadcasts);
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[0].payload,
        json!({ "resource": "posts", "key": null, "op": "changed" })
    );
    assert_eq!(
        sent[1].payload,
        json!({ "resource": "tags", "key": tag.id.to_string(), "op": "changed" })
    );

    Ok(())
}

#[laravel::test(app = live)]
async fn mcp_writes_publish_like_the_panels_own(app: Application) -> laravel::Result<()> {
    let secret = token().await?;
    let tag = create!(Tag { name: "open" }).await?;
    let broadcasts = broadcast::fake();

    call(
        &app,
        &secret,
        "update_record",
        json!({ "resource": "tags", "key": tag.id, "data": { "name": "closed" } }),
    )
    .await;
    call(
        &app,
        &secret,
        "delete_record",
        json!({ "resource": "tags", "key": tag.id }),
    )
    .await;

    let sent = changes(&broadcasts);
    assert_eq!(sent.len(), 2);
    let key = tag.id.to_string();
    assert_eq!(
        sent[0].payload,
        json!({ "resource": "tags", "key": key, "op": "updated" })
    );
    assert_eq!(
        sent[1].payload,
        json!({ "resource": "tags", "key": key, "op": "deleted" })
    );

    Ok(())
}

#[laravel::test(app = off)]
async fn nothing_is_published_or_shared_when_live_is_off(app: Application) -> laravel::Result<()> {
    let user = admin_user().await?;
    let broadcasts = broadcast::fake();

    app.post("/admin/tags").json(json!({ "name": "Rust" })).await;
    let tag = Tag::query().first().await?.expect("the tag is stored");
    LiveUpdates::updated::<Tags>(&tag).await;
    LiveUpdates::refresh::<Tags>().await;

    broadcasts.assert_nothing_broadcasted();
    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.live", json!(null));
    app.get(format!("/admin/tags/{}/edit", tag.id))
        .await
        .assert_inertia()
        .missing("live");
    authorize(&app, &user, "private-laravel-admin.live.tags")
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = polling)]
async fn polling_alone_publishes_nothing_and_shares_no_socket(app: Application) -> laravel::Result<()> {
    let tag = create!(Tag { name: "Rust" }).await?;
    let broadcasts = broadcast::fake();

    app.put(format!("/admin/tags/{}", tag.id))
        .json(json!({ "name": "Rustacean" }))
        .await;

    broadcasts.assert_nothing_broadcasted();
    let page = app.get(format!("/admin/tags/{}/edit", tag.id)).await.assert_inertia();
    page.equals("admin.live.pollInterval", 10_000)
        .equals("admin.live.broadcast", json!(null))
        .equals("live.record.presence", json!(null));

    Ok(())
}

#[laravel::test(app = live)]
async fn the_shared_prop_lists_what_the_user_can_listen_to(app: Application) -> laravel::Result<()> {
    create!(Post {
        title: "Draft",
        status: "draft"
    })
    .await?;
    let reader = User::factory().create().await?;
    let admin = admin_user().await?;

    let page = app.get("/admin").acting_as(&reader).await.assert_inertia();
    page.equals(
        "admin.live",
        json!({
            "pollInterval": 30_000,
            "broadcast": {
                "key": "test-key",
                "endpoint": "http://localhost:8080",
                "authEndpoint": "/admin/broadcasting/auth",
            },
            "channels": {
                "posts": "laravel-admin.live.posts",
                "tags": "laravel-admin.live.tags",
            },
            "badges": ["posts"],
            "member": reader.id.to_string(),
        }),
    );

    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("admin.live.channels.vault", "laravel-admin.live.vault")
        .equals("admin.live.member", admin.id.to_string());

    Ok(())
}

#[laravel::test(app = live)]
async fn pages_carry_their_own_channels_and_their_relation_managers(app: Application) -> laravel::Result<()> {
    let tag = create!(Tag { name: "Rust" }).await?;
    let key = tag.id.to_string();

    app.get("/admin/tags")
        .await
        .assert_inertia()
        .equals("live", json!({ "channels": { "tags": "laravel-admin.live.tags" } }));

    let edit = app.get(format!("/admin/tags/{key}/edit")).await.assert_inertia();
    edit.equals(
        "live",
        json!({
            "channels": { "tags": "laravel-admin.live.tags", "posts": "laravel-admin.live.posts" },
            "record": {
                "resource": "tags",
                "key": key,
                "presence": format!("laravel-admin.live.tags.{key}"),
            },
        }),
    );

    Ok(())
}

#[laravel::test(app = without_presence)]
async fn presence_can_be_switched_off(app: Application) -> laravel::Result<()> {
    let tag = create!(Tag { name: "Rust" }).await?;
    let user = User::factory().create().await?;

    app.get(format!("/admin/tags/{}/edit", tag.id))
        .await
        .assert_inertia()
        .equals("admin.live.pollInterval", json!(null))
        .equals("live.record.presence", json!(null));
    authorize(&app, &user, &format!("presence-laravel-admin.live.tags.{}", tag.id))
        .await
        .assert_forbidden();
    authorize(&app, &user, "private-laravel-admin.live.tags")
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = live)]
async fn a_resources_channel_follows_can_view_any(app: Application) -> laravel::Result<()> {
    let reader = User::factory().create().await?;
    let admin = admin_user().await?;

    authorize(&app, &admin, "private-laravel-admin.live.vault")
        .await
        .assert_ok();
    authorize(&app, &reader, "private-laravel-admin.live.vault")
        .await
        .assert_forbidden();
    authorize(&app, &reader, "private-laravel-admin.live.tags")
        .await
        .assert_ok();
    authorize(&app, &reader, "private-laravel-admin.live.nope")
        .await
        .assert_forbidden();
    authorize(&app, &reader, "private-laravel-admin.notifications.1")
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test(app = live)]
async fn a_records_presence_channel_follows_can_view_and_names_the_member(app: Application) -> laravel::Result<()> {
    let admin = admin_user().await?;
    let reader = User::factory().create().await?;
    let open = create!(Tag { name: "open" }).await?;
    let classified = create!(Tag { name: "classified" }).await?;

    let granted = authorize(&app, &admin, &format!("presence-laravel-admin.live.vault.{}", open.id)).await;
    granted.assert_ok();
    let data: Value = serde_json::from_str(granted.json()["channel_data"].as_str().unwrap_or_default())?;
    assert_eq!(data["user_id"], admin.id.to_string());
    assert_eq!(
        data["user_info"],
        json!({ "id": admin.id.to_string(), "name": "Admin" })
    );

    authorize(
        &app,
        &admin,
        &format!("presence-laravel-admin.live.vault.{}", classified.id),
    )
    .await
    .assert_forbidden();
    authorize(&app, &reader, &format!("presence-laravel-admin.live.vault.{}", open.id))
        .await
        .assert_forbidden();
    authorize(&app, &admin, "presence-laravel-admin.live.vault.999")
        .await
        .assert_forbidden();
    authorize(&app, &reader, &format!("presence-laravel-admin.live.tags.{}", open.id))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = tenants)]
async fn tenant_channels_are_scoped_and_isolated(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    let bob = User::factory().create().await?;
    let acme = create!(Team {
        name: "Acme",
        slug: "acme"
    })
    .await?;
    acme.users().attach(&alice).await?;
    let globex = create!(Team {
        name: "Globex",
        slug: "globex"
    })
    .await?;
    globex.users().attach(&bob).await?;
    let tag = create!(Tag {
        name: "Rust",
        team_id: acme.id
    })
    .await?;
    let broadcasts = broadcast::fake();

    authorize(&app, &alice, "private-laravel-admin.live.acme.plain")
        .await
        .assert_ok();
    authorize(
        &app,
        &alice,
        &format!("presence-laravel-admin.live.acme.plain.{}", tag.id),
    )
    .await
    .assert_ok();
    authorize(&app, &bob, "private-laravel-admin.live.acme.plain")
        .await
        .assert_forbidden();
    authorize(&app, &alice, "private-laravel-admin.live.plain")
        .await
        .assert_forbidden();

    app.get("/admin/acme")
        .acting_as(&alice)
        .await
        .assert_inertia()
        .equals("admin.live.channels.plain", "laravel-admin.live.acme.plain");
    app.put(format!("/admin/acme/plain/{}", tag.id))
        .acting_as(&alice)
        .json(json!({ "name": "Rustacean" }))
        .await;
    let sent = changes(&broadcasts);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].channels, ["private-laravel-admin.live.acme.plain"]);

    Ok(())
}

#[laravel::test(app = live)]
async fn application_code_announces_its_own_writes(_app: Application) -> laravel::Result<()> {
    let tag = create!(Tag { name: "Rust" }).await?;
    let broadcasts = broadcast::fake();

    LiveUpdates::created::<Tags>(&tag).await;
    LiveUpdates::updated::<Tags>(&tag).await;
    LiveUpdates::deleted::<Tags>(&tag).await;
    LiveUpdates::refresh::<Tags>().await;

    let key = tag.id.to_string();
    let payloads: Vec<Value> = changes(&broadcasts).into_iter().map(|record| record.payload).collect();
    assert_eq!(
        payloads,
        [
            json!({ "resource": "tags", "key": key, "op": "created" }),
            json!({ "resource": "tags", "key": key, "op": "updated" }),
            json!({ "resource": "tags", "key": key, "op": "deleted" }),
            json!({ "resource": "tags", "key": null, "op": "changed" }),
        ]
    );

    Ok(())
}
