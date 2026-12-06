use std::time::Duration;

use app::http::middleware::HandleInertiaRequests;
use app::models::{Team, User};
use laravel::broadcast;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, AdminUser, Notification, Panel};
use serde_json::json;

laravel::db::migrations!(fn migrations = "database/migrations");

fn configure(panel: Panel) -> Panel {
    panel.user(|request| async move {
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

fn live() -> Application {
    builder("reverb", |panel| configure(panel).database_notifications_broadcast())
}

fn offline() -> Application {
    builder("log", |panel| configure(panel).database_notifications_broadcast())
}

fn inbox_only() -> Application {
    builder("reverb", |panel| configure(panel).database_notifications())
}

fn polling_only() -> Application {
    builder("reverb", |panel| {
        configure(panel).database_notifications_polling(Duration::from_secs(30))
    })
}

fn tenants() -> Application {
    builder("reverb", |panel| {
        configure(panel).tenant::<Team>().database_notifications_broadcast()
    })
}

async fn authorize(app: &Application, user: &User, channel: &str) -> laravel::testing::TestResponse {
    app.post("/admin/broadcasting/auth")
        .acting_as(user)
        .json(json!({ "socket_id": "1234.5678", "channel_name": channel }))
        .await
}

async fn member_of(name: &str, slug: &str, users: &[&User]) -> laravel::Result<Team> {
    let team = create!(Team { name, slug }).await?;
    for user in users {
        team.users().attach(*user).await?;
    }
    Ok(team)
}

#[laravel::test(app = live)]
async fn a_sent_notification_is_stored_and_broadcast_to_its_recipient(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let broadcasts = broadcast::fake();

    Notification::make()
        .title("Deployed")
        .body("Version 2")
        .success()
        .send_to(&user)
        .await?;

    app.assert_database_count("admin_notifications", 1).await;
    let sent = broadcasts.broadcast_named("notification.created");
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].channels,
        [format!("private-laravel-admin.notifications.{}", user.id)]
    );
    let notification = &sent[0].payload["notification"];
    assert_eq!(notification["title"], "Deployed");
    assert_eq!(notification["body"], "Version 2");
    assert_eq!(notification["status"], "success");
    assert_eq!(notification["readAt"], json!(null));
    assert!(notification["id"].as_i64().is_some_and(|id| id > 0));
    assert!(notification["createdAt"].is_string());

    Ok(())
}

#[laravel::test(app = live)]
async fn every_recipient_gets_a_broadcast_on_their_own_channel(app: Application) -> laravel::Result<()> {
    let ann = User::factory().create().await?;
    let bob = User::factory().create().await?;
    let broadcasts = broadcast::fake();

    Notification::make()
        .title("Maintenance")
        .send_to_many([&ann, &bob])
        .await?;

    app.assert_database_count("admin_notifications", 2).await;
    let sent = broadcasts.broadcast_named("notification.created");
    let channels: Vec<_> = sent.iter().flat_map(|record| record.channels.clone()).collect();
    assert_eq!(
        channels,
        [
            format!("private-laravel-admin.notifications.{}", ann.id),
            format!("private-laravel-admin.notifications.{}", bob.id),
        ]
    );
    assert_ne!(
        sent[0].payload["notification"]["id"],
        sent[1].payload["notification"]["id"]
    );

    Ok(())
}

#[laravel::test(app = live)]
async fn a_broadcast_only_notification_is_not_stored(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let broadcasts = broadcast::fake();

    Notification::make()
        .title("Heads up")
        .warning()
        .broadcast_to(&user)
        .await?;

    app.assert_database_count("admin_notifications", 0).await;
    let sent = broadcasts.broadcast_named("notification.broadcast");
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].channels,
        [format!("private-laravel-admin.notifications.{}", user.id)]
    );
    assert_eq!(sent[0].payload["notification"]["title"], "Heads up");
    assert_eq!(sent[0].payload["notification"]["status"], "warning");
    assert!(sent[0].payload["notification"].get("id").is_none());
    assert!(sent[0].payload["notification"]["createdAt"].is_string());
    assert!(broadcasts.broadcast_named("notification.created").is_empty());

    Ok(())
}

#[laravel::test(app = inbox_only)]
async fn nothing_is_broadcast_when_the_panel_does_not_opt_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let broadcasts = broadcast::fake();

    Notification::make().title("Quiet").send_to(&user).await?;
    Notification::make().title("Quiet").broadcast_to(&user).await?;
    app.post("/admin/notifications/read").acting_as(&user).await.assert_ok();

    app.assert_database_count("admin_notifications", 1).await;
    broadcasts.assert_nothing_broadcasted();
    authorize(&app, &user, &format!("private-laravel-admin.notifications.{}", user.id))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = polling_only)]
async fn polling_alone_shares_no_socket(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.notifications.pollInterval", 30_000)
        .equals("admin.notifications.broadcast", json!(null));

    Ok(())
}

#[laravel::test(app = live)]
async fn the_page_carries_what_the_browser_needs_to_listen(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.notifications.pollInterval", 30_000)
        .equals("admin.notifications.broadcast.key", "test-key")
        .equals("admin.notifications.broadcast.authEndpoint", "/admin/broadcasting/auth")
        .equals(
            "admin.notifications.broadcast.channel",
            format!("laravel-admin.notifications.{}", user.id),
        );

    Ok(())
}

#[laravel::test(app = offline)]
async fn without_a_reverb_connection_the_browser_keeps_polling(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.notifications.pollInterval", 30_000)
        .equals("admin.notifications.broadcast", json!(null));

    Ok(())
}

#[laravel::test(app = live)]
async fn reading_and_deleting_reach_the_users_other_tabs(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let broadcasts = broadcast::fake();
    Notification::make().title("One").send_to(&user).await?;
    Notification::make().title("Two").send_to(&user).await?;
    let first = app.get("/admin/notifications").acting_as(&user).await.json()["data"][1]["id"]
        .as_i64()
        .unwrap_or_default();
    let channel = format!("private-laravel-admin.notifications.{}", user.id);

    app.post(format!("/admin/notifications/{first}/read"))
        .acting_as(&user)
        .await
        .assert_ok();
    let read = broadcasts.broadcast_named("notification.read");
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].channels, std::slice::from_ref(&channel));
    assert_eq!(read[0].payload, json!({ "id": first, "unread": 1 }));

    app.post("/admin/notifications/read").acting_as(&user).await.assert_ok();
    assert_eq!(
        broadcasts.broadcast_named("notification.read")[1].payload,
        json!({ "id": null, "unread": 0 })
    );

    app.delete(format!("/admin/notifications/{first}"))
        .acting_as(&user)
        .await
        .assert_ok();
    assert_eq!(
        broadcasts.broadcast_named("notification.deleted")[0].payload,
        json!({ "id": first, "unread": 0 })
    );

    app.delete("/admin/notifications").acting_as(&user).await.assert_ok();
    let deleted = broadcasts.broadcast_named("notification.deleted");
    assert_eq!(deleted[1].payload, json!({ "id": null, "unread": 0 }));
    assert_eq!(deleted[1].channels, [channel]);

    Ok(())
}

#[laravel::test(app = live)]
async fn a_user_can_only_subscribe_to_their_own_channel(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let channel = format!("private-laravel-admin.notifications.{}", owner.id);

    let granted = authorize(&app, &owner, &channel).await;
    granted.assert_ok();
    assert!(
        granted.json()["auth"]
            .as_str()
            .is_some_and(|auth| auth.starts_with("test-key:"))
    );
    authorize(&app, &other, &channel).await.assert_forbidden();
    app.post("/admin/broadcasting/auth")
        .json(json!({ "socket_id": "1234.5678", "channel_name": channel }))
        .await
        .assert_unauthorized();
    authorize(&app, &owner, "private-laravel-admin.notifications.999")
        .await
        .assert_forbidden();
    authorize(&app, &owner, "private-someone-elses-channel")
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test(app = tenants)]
async fn tenant_channels_are_isolated(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    let bob = User::factory().create().await?;
    member_of("Acme", "acme", &[&alice]).await?;
    member_of("Initech", "initech", &[&alice]).await?;
    member_of("Globex", "globex", &[&bob]).await?;
    let channel = |tenant: &str, user: &User| format!("private-laravel-admin.notifications.{tenant}.{}", user.id);

    authorize(&app, &alice, &channel("acme", &alice)).await.assert_ok();
    authorize(&app, &alice, &channel("initech", &alice)).await.assert_ok();
    authorize(&app, &alice, &channel("globex", &alice))
        .await
        .assert_forbidden();
    authorize(&app, &alice, &channel("acme", &bob)).await.assert_forbidden();
    authorize(&app, &bob, &channel("acme", &alice)).await.assert_forbidden();
    authorize(&app, &bob, &channel("globex", &bob)).await.assert_ok();
    authorize(
        &app,
        &alice,
        &format!("private-laravel-admin.notifications.{}", alice.id),
    )
    .await
    .assert_forbidden();

    Ok(())
}

#[laravel::test(app = tenants)]
async fn a_tenants_page_listens_and_publishes_on_that_tenants_channel(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    member_of("Acme", "acme", &[&alice]).await?;
    member_of("Initech", "initech", &[&alice]).await?;
    Notification::make().title("Hello").send_to(&alice).await?;
    let id = app.get("/admin/acme/notifications").acting_as(&alice).await.json()["data"][0]["id"]
        .as_i64()
        .unwrap_or_default();
    let broadcasts = broadcast::fake();

    app.get("/admin/initech")
        .acting_as(&alice)
        .await
        .assert_inertia()
        .equals(
            "admin.notifications.broadcast.channel",
            format!("laravel-admin.notifications.initech.{}", alice.id),
        );

    app.post(format!("/admin/acme/notifications/{id}/read"))
        .acting_as(&alice)
        .await
        .assert_ok();
    let read = broadcasts.broadcast_named("notification.read");
    assert_eq!(read.len(), 1);
    assert_eq!(
        read[0].channels,
        [format!("private-laravel-admin.notifications.acme.{}", alice.id)]
    );

    Ok(())
}

#[laravel::test(app = tenants)]
async fn a_notification_sent_outside_a_tenant_is_stored_without_a_broadcast(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    let broadcasts = broadcast::fake();

    Notification::make().title("From a job").send_to(&alice).await?;

    app.assert_database_count("admin_notifications", 1).await;
    broadcasts.assert_nothing_broadcasted();

    Ok(())
}
