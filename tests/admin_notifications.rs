//! Flash notifications (toasts) and the database inbox behind the header bell.

use std::time::Duration;

use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{
    Action, AdminServiceProvider, AdminUser, Form, Notification, NotificationAction, Panel, Resource, Table,
    TextColumn, TextInput,
};
use serde_json::json;

laravel::db::migrations!(fn migrations = "database/migrations");

struct Posts;

#[laravel::input(fills = Post)]
#[validate(anyone)]
struct PostInput {
    title: String,
}

impl Resource for Posts {
    type Model = Post;
    type Input = PostInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required())
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("title"))
            .actions([plain(), several(), custom()])
    }
}

fn plain() -> Action {
    Action::make("plain")
        .success_message("Done.")
        .handle(|_: Post, _| async { Ok(()) })
}

/// Sends two notifications, which both reach the next page.
fn several() -> Action {
    Action::make("several").handle(|_: Post, _| async {
        Notification::make().title("First").body("One").info().send()?;
        Notification::make()
            .title("Second")
            .danger()
            .icon("flag")
            .persistent()
            .duration(Duration::from_secs(9))
            .action(NotificationAction::make("Open").url("/admin/posts").mark_as_read())
            .send()
    })
}

/// A notification of its own replaces the default message.
fn custom() -> Action {
    Action::make("custom")
        .success_message("Never shown.")
        .handle(|_: Post, _| async { Notification::make().title("Mine").warning().send() })
}

fn configure(panel: Panel) -> Panel {
    panel
        .user(|request| async move {
            let user: Option<User> = request.user().await?;
            Ok(user.map(|user| AdminUser::new(user.name).id(user.id)))
        })
        .resource::<Posts>()
}

fn builder(configure: impl Fn(Panel) -> Panel + Send + Sync + 'static) -> Application {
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
            providers.add(AdminServiceProvider::new(configure));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

fn inbox() -> Application {
    builder(|panel| configure(panel).database_notifications())
}

fn without_inbox() -> Application {
    builder(configure)
}

fn polling() -> Application {
    builder(|panel| configure(panel).database_notifications_polling(Duration::from_secs(30)))
}

async fn run(app: &Application, user: &User, action: &str, post: &Post) -> laravel::testing::TestResponse {
    app.post(format!("/admin/posts/actions/{action}"))
        .acting_as(user)
        .from("/admin/posts")
        .json(json!({ "keys": [post.id] }))
        .follow_redirects()
        .await
}

async fn notify(user: &User, title: &str) -> laravel::Result<()> {
    Notification::make().title(title).send_to(user).await
}

// Toasts

#[laravel::test(app = without_inbox)]
async fn a_plain_success_message_is_a_success_notification(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let post = create!(Post { title: "A" }).await?;

    run(&app, &user, "plain", &post)
        .await
        .assert_inertia()
        .missing_flash("notifications.1")
        .flash("notifications.0", json!({ "title": "Done.", "status": "success" }));

    Ok(())
}

#[laravel::test(app = without_inbox)]
async fn a_handler_sends_several_rich_notifications(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let post = create!(Post { title: "A" }).await?;

    run(&app, &user, "several", &post)
        .await
        .assert_inertia()
        .has_flash("notifications.1")
        .missing_flash("notifications.2")
        .flash(
            "notifications.0",
            json!({ "title": "First", "body": "One", "status": "info" }),
        )
        .flash(
            "notifications.1",
            json!({
                "title": "Second",
                "status": "danger",
                "icon": "flag",
                "duration": 9000,
                "persistent": true,
                "actions": [{ "label": "Open", "url": "/admin/posts", "markAsRead": true }],
            }),
        );

    Ok(())
}

#[laravel::test(app = without_inbox)]
async fn a_handlers_notification_replaces_the_default_message(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let post = create!(Post { title: "A" }).await?;

    run(&app, &user, "custom", &post)
        .await
        .assert_inertia()
        .missing_flash("notifications.1")
        .flash("notifications.0", json!({ "title": "Mine", "status": "warning" }));

    Ok(())
}

// The inbox

#[laravel::test(app = inbox)]
async fn the_unread_count_is_a_shared_prop(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    notify(&user, "One").await?;
    notify(&user, "Two").await?;
    notify(&other, "Not yours").await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.notifications.unread", 2)
        .equals("admin.notifications.url", "/admin/notifications")
        .equals("admin.notifications.pollInterval", json!(null));

    Ok(())
}

#[laravel::test(app = polling)]
async fn polling_is_opt_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.notifications.pollInterval", 30_000);

    Ok(())
}

#[laravel::test(app = without_inbox)]
async fn a_panel_without_an_inbox_has_no_endpoints(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.notifications", json!(null));
    app.get("/admin/notifications")
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = inbox)]
async fn the_list_is_newest_first_and_paginated(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    for number in 1..=20 {
        Notification::make()
            .title(format!("N{number}"))
            .body("Body")
            .success()
            .action(NotificationAction::make("Go").url("/admin"))
            .send_to(&user)
            .await?;
    }

    let first = app.get("/admin/notifications").acting_as(&user).await;
    first
        .assert_ok()
        .assert_json_count_at("data", 15)
        .assert_json_path("data.0.title", "N20")
        .assert_json_path("data.0.body", "Body")
        .assert_json_path("data.0.status", "success")
        .assert_json_path("data.0.actions.0.url", "/admin")
        .assert_json_path("data.0.readAt", json!(null))
        .assert_json_path("data.14.title", "N6")
        .assert_json_path("hasMore", true)
        .assert_json_path("unread", 20);
    let before = first.json()["data"][14]["id"].as_i64().unwrap_or_default();

    app.get(format!("/admin/notifications?before={before}"))
        .acting_as(&user)
        .await
        .assert_json_count_at("data", 5)
        .assert_json_path("data.0.title", "N5")
        .assert_json_path("data.4.title", "N1")
        .assert_json_path("hasMore", false);

    Ok(())
}

#[laravel::test(app = inbox)]
async fn notifications_are_marked_read_and_cleared(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    for title in ["A", "B", "C"] {
        notify(&user, title).await?;
    }
    let list = app.get("/admin/notifications").acting_as(&user).await;
    let id = |index: usize| list.json()["data"][index]["id"].as_i64().unwrap_or_default();
    let (c, b, a) = (id(0), id(1), id(2));

    app.post(format!("/admin/notifications/{c}/read"))
        .acting_as(&user)
        .await
        .assert_json_path("unread", 2);
    app.get("/admin/notifications")
        .acting_as(&user)
        .await
        .assert_json_path("unread", 2)
        .assert_json_path_where("data.0.readAt", |read_at: String| !read_at.is_empty())
        .assert_json_path("data.1.readAt", json!(null));

    app.post("/admin/notifications/read").acting_as(&user).await.assert_ok();
    app.get("/admin/notifications")
        .acting_as(&user)
        .await
        .assert_json_path("unread", 0)
        .assert_json_count_at("data", 3);

    app.delete(format!("/admin/notifications/{b}"))
        .acting_as(&user)
        .await
        .assert_ok();
    app.get("/admin/notifications")
        .acting_as(&user)
        .await
        .assert_json_count_at("data", 2)
        .assert_json_path("data.1.id", a);

    app.delete("/admin/notifications").acting_as(&user).await.assert_ok();
    app.get("/admin/notifications")
        .acting_as(&user)
        .await
        .assert_json_count_at("data", 0)
        .assert_json_path("hasMore", false);

    Ok(())
}

#[laravel::test(app = inbox)]
async fn a_user_only_touches_their_own_notifications(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let intruder = User::factory().create().await?;
    notify(&owner, "Private").await?;
    let list = app.get("/admin/notifications").acting_as(&owner).await;
    let id = list.json()["data"][0]["id"].as_i64().unwrap_or_default();

    app.get("/admin/notifications")
        .acting_as(&intruder)
        .await
        .assert_json_count_at("data", 0)
        .assert_json_path("unread", 0);
    app.post(format!("/admin/notifications/{id}/read"))
        .acting_as(&intruder)
        .await
        .assert_ok();
    app.post("/admin/notifications/read")
        .acting_as(&intruder)
        .await
        .assert_ok();
    app.delete(format!("/admin/notifications/{id}"))
        .acting_as(&intruder)
        .await
        .assert_ok();
    app.delete("/admin/notifications")
        .acting_as(&intruder)
        .await
        .assert_ok();

    app.get("/admin/notifications")
        .acting_as(&owner)
        .await
        .assert_json_count_at("data", 1)
        .assert_json_path("unread", 1)
        .assert_json_path("data.0.title", "Private");

    Ok(())
}

#[laravel::test(app = inbox)]
async fn guests_have_no_inbox(app: Application) -> laravel::Result<()> {
    app.get("/admin/notifications").await.assert_unauthorized();
    app.post("/admin/notifications/read").await.assert_unauthorized();
    app.delete("/admin/notifications").await.assert_unauthorized();

    Ok(())
}

#[laravel::test(app = inbox)]
async fn one_notification_goes_to_many_users(app: Application) -> laravel::Result<()> {
    let users = User::factory().count(3).create().await?;

    Notification::make().title("Everyone").send_to_many(&users).await?;

    for user in &users {
        app.get("/admin/notifications")
            .acting_as(user)
            .await
            .assert_json_count_at("data", 1)
            .assert_json_path("data.0.title", "Everyone");
    }

    Ok(())
}
