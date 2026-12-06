mod multi_panel_support;

use app::models::{Post, User};
use laravel::broadcast;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel_admin::Notification;
use laravel_admin::activity::{ActivityEntry, NewActivity};
use laravel_admin::tokens::{self, AccessToken};
use multi_panel_support::{chained, exporting};
use serde_json::{Value, json};

async fn ping(app: &Application, path: &str, secret: &str) -> laravel::testing::TestResponse {
    app.post(path)
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        .await
}

#[laravel::test(app = chained)]
async fn an_access_token_only_opens_the_mcp_endpoint_of_its_own_panel(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let admin = AccessToken::issue(user.id, "Admin").create().await?;
    let portal = AccessToken::issue(user.id, "Portal").panel("app").create().await?;

    assert_eq!(admin.token.panel, "admin");
    assert_eq!(portal.token.panel, "app");

    ping(&app, "/admin/mcp", &admin.plain_text).await.assert_ok();
    ping(&app, "/app/mcp", &portal.plain_text).await.assert_ok();
    ping(&app, "/app/mcp", &admin.plain_text).await.assert_unauthorized();
    ping(&app, "/admin/mcp", &portal.plain_text).await.assert_unauthorized();
    Ok(())
}

#[laravel::test(app = chained)]
async fn the_token_pages_list_and_create_per_panel(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    AccessToken::issue(user.id, "Admin only").create().await?;

    app.post("/app/access-tokens")
        .acting_as(&user)
        .json(json!({ "name": "Portal only" }))
        .await;
    let created = tokens::list_for("app", user.id).await?;
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].name, "Portal only");
    assert_eq!(tokens::list_for("admin", user.id).await?.len(), 1);

    let portal = app.get("/app/access-tokens").acting_as(&user).await;
    let rows = portal
        .assert_inertia()
        .prop("table.rows.data")
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(rows.as_array().map(Vec::len), Some(1));
    assert_eq!(rows[0]["values"]["name"], "Portal only");

    let admin = app.get("/admin/access-tokens").acting_as(&user).await;
    let rows = admin
        .assert_inertia()
        .prop("table.rows.data")
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(rows.as_array().map(Vec::len), Some(1));
    assert_eq!(rows[0]["values"]["name"], "Admin only");
    Ok(())
}

async fn upload(app: &Application, panel: &str) -> String {
    let response = app
        .post(format!("/{panel}/-/uploads"))
        .header("Accept", "application/json")
        .attach("file", Attachment::fake_image("cover.png", 8, 8))
        .await;
    response.assert_ok();
    response.json()["token"].as_str().unwrap().to_owned()
}

#[laravel::test(app = chained)]
async fn an_upload_token_is_only_accepted_by_the_panel_that_issued_it(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _public = storage::fake("public")?;
    let portal_token = upload(&app, "app").await;

    let rejected = app
        .post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Foreign cover", "status": "draft", "cover": portal_token }))
        .await;
    rejected.assert_status(422);
    assert!(
        Post::query()
            .filter(Post::title.eq("Foreign cover"))
            .first()
            .await?
            .is_none()
    );

    let accepted = app
        .post("/app/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Own cover", "status": "draft", "cover": portal_token }))
        .await;
    assert!(
        accepted.status().is_redirection() || accepted.status().is_success(),
        "{}",
        accepted.text()
    );
    let post = Post::query()
        .filter(Post::title.eq("Own cover"))
        .first()
        .await?
        .expect("saved");
    assert!(post.cover.is_some());
    Ok(())
}

#[laravel::test(app = chained)]
async fn a_notification_belongs_to_one_panel_and_its_channel(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let broadcasts = broadcast::fake();

    Notification::make().title("For admin").send_to(&user).await?;
    Notification::make()
        .title("For portal")
        .panel("app")
        .send_to(&user)
        .await?;

    let channels: Vec<_> = broadcasts
        .broadcast_named("notification.created")
        .into_iter()
        .flat_map(|record| record.channels)
        .collect();
    assert_eq!(
        channels,
        [
            format!("private-laravel-admin.notifications.{}", user.id),
            format!("private-laravel-admin.panel.app.notifications.{}", user.id),
        ]
    );

    let admin = app
        .get("/admin/notifications")
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    let portal = app.get("/app/notifications").acting_as(&user).await.assert_ok().json();
    assert_eq!(admin["data"].as_array().map(Vec::len), Some(1));
    assert_eq!(admin["data"][0]["title"], "For admin");
    assert_eq!(portal["data"].as_array().map(Vec::len), Some(1));
    assert_eq!(portal["data"][0]["title"], "For portal");

    app.post("/app/notifications/read").acting_as(&user).await.assert_ok();
    let admin = app.get("/admin").acting_as(&user).await;
    admin.assert_inertia().equals("admin.notifications.unread", 1);
    let portal = app.get("/app").acting_as(&user).await;
    portal.assert_inertia().equals("admin.notifications.unread", 0);
    Ok(())
}

async fn authorize(app: &Application, panel: &str, user: &User, channel: &str) -> laravel::testing::TestResponse {
    app.post(format!("/{panel}/broadcasting/auth"))
        .acting_as(user)
        .json(json!({ "socket_id": "1234.5678", "channel_name": channel }))
        .await
}

#[laravel::test(app = chained)]
async fn broadcast_auth_only_covers_the_channels_of_its_own_panel(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let admin_channel = format!("private-laravel-admin.notifications.{}", user.id);
    let portal_channel = format!("private-laravel-admin.panel.app.notifications.{}", user.id);

    authorize(&app, "admin", &user, &admin_channel).await.assert_ok();
    authorize(&app, "app", &user, &portal_channel).await.assert_ok();
    authorize(&app, "admin", &user, &portal_channel)
        .await
        .assert_forbidden();
    authorize(&app, "app", &user, &admin_channel).await.assert_forbidden();
    Ok(())
}

#[laravel::test(app = chained)]
async fn the_shared_socket_config_names_the_panels_channel(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals(
            "admin.notifications.broadcast.channel",
            format!("laravel-admin.notifications.{}", user.id),
        )
        .equals("admin.notifications.broadcast.authEndpoint", "/admin/broadcasting/auth");
    app.get("/app")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals(
            "admin.notifications.broadcast.channel",
            format!("laravel-admin.panel.app.notifications.{}", user.id),
        )
        .equals("admin.notifications.broadcast.authEndpoint", "/app/broadcasting/auth");
    Ok(())
}

#[laravel::test(app = chained)]
async fn saved_views_belong_to_one_panel(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    app.post("/app/posts/actions/views:save")
        .acting_as(&user)
        .from("/app/posts")
        .json(json!({ "name": "Mine", "state": { "search": "x" } }))
        .await;

    let portal = app.get("/app/posts").acting_as(&user).await;
    portal.assert_inertia().equals("table.views.saved.0.name", "Mine");
    let admin = app.get("/admin/posts").acting_as(&user).await;
    assert!(admin.assert_inertia().prop("table.views.saved.0").is_none());
    app.assert_database_count("admin_table_views", 1).await;
    Ok(())
}

#[laravel::test(app = chained)]
async fn activity_belongs_to_one_panel(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    app.post("/app/posts")
        .acting_as(&user)
        .json(json!({ "title": "Portal post", "status": "draft" }))
        .await;
    NewActivity::ui("posts", "create").actor(user.id).record().await?;

    let entries = ActivityEntry::query().get().await?;
    let mut panels: Vec<_> = entries.iter().map(|entry| entry.panel.as_str()).collect();
    panels.sort_unstable();
    assert_eq!(panels, ["admin", "app"]);

    app.get("/app/activity")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("table.rows.total", 1);
    app.get("/admin/activity")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("table.rows.total", 1);
    Ok(())
}

#[laravel::test(app = exporting)]
async fn an_export_link_only_works_on_the_panel_that_made_it(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let response = app
        .post("/app/authors/actions/export")
        .from("/app/authors")
        .json(json!({ "data": { "format": "csv", "columns": ["name"] } }))
        .follow_redirects()
        .await;
    let url = response
        .assert_inertia()
        .page()
        .flash
        .get("download")
        .and_then(Value::as_str)
        .expect("a download link")
        .to_owned();
    assert!(url.starts_with("/app/-/downloads"), "{url}");

    app.get(&url).await.assert_ok();
    app.get(url.replacen("/app/", "/admin/", 1)).await.assert_not_found();
    Ok(())
}

#[laravel::test(app = exporting)]
async fn import_progress_belongs_to_the_panel_that_started_it(app: Application) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let id = laravel::db::table("admin_imports")
        .insert_get_id(
            laravel::db::values! {
                panel: "app",
                resource: "authors",
                status: "queued",
                file: "admin-imports/x.csv",
                file_name: "x.csv",
                options: "{}",
                total: 1,
                created_at: now,
                updated_at: now
            },
            "id",
        )
        .await?;

    app.get(format!("/app/-/imports/{id}")).await.assert_ok();
    app.get(format!("/admin/-/imports/{id}")).await.assert_not_found();
    Ok(())
}

#[laravel::test(app = chained)]
async fn the_locale_cookie_is_named_per_panel(app: Application) -> laravel::Result<()> {
    let admin = app.get("/admin").await;
    let portal = app.get("/app").await;
    assert_eq!(
        admin.assert_inertia().prop("admin.localeUrl").cloned(),
        Some(json!("/admin/-/locale"))
    );
    assert_eq!(
        portal.assert_inertia().prop("admin.localeUrl").cloned(),
        Some(json!("/app/-/locale"))
    );
    Ok(())
}
