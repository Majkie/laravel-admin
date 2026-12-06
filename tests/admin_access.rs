use std::time::Duration;

use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, User};
use laravel::auth::Authenticate;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::activity::{self, ActivityEntry, NewActivity};
use laravel_admin::tokens::{self, AccessToken, TokenGuard};
use laravel_admin::{AdminServiceProvider, AdminUser, Form, Panel, Resource, Table, TextColumn, TextInput};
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
        table.column(TextColumn::make("title"))
    }
}

struct Guards;

impl ServiceProvider for Guards {
    fn register(&self, app: &mut Registrar) {
        app.instance(TokenGuard::<User>::new());
        app.routing().web(|route| {
            route
                .middleware(Authenticate::via::<TokenGuard<User>>())
                .group(|route| {
                    route.get("/whoami", async |Authenticated(user): Authenticated<User>| user.email);
                });
        });
    }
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
            providers.add(Guards);
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

fn tokens_panel() -> Application {
    builder(|panel| configure(panel).access_tokens())
}

fn logged() -> Application {
    builder(|panel| configure(panel).access_tokens().activity_log())
}

fn quiet() -> Application {
    builder(configure)
}

async fn entries() -> laravel::Result<Vec<ActivityEntry>> {
    ActivityEntry::query().order_by(ActivityEntry::id.asc()).get().await
}

fn past() -> laravel::time::Timestamp {
    laravel::now()
        .timestamp()
        .checked_sub(Duration::from_secs(3600))
        .unwrap()
}

#[laravel::test(app = tokens_panel)]
async fn a_token_is_stored_hashed_and_authenticates(_app: Application) -> laravel::Result<()> {
    let issued = AccessToken::issue(7, "Claude").create().await?;

    assert!(issued.plain_text.starts_with("lpa_"));
    assert_ne!(issued.token.token_hash, issued.plain_text);
    assert_eq!(issued.token.token_hash, tokens::hash(&issued.plain_text));
    assert!(!issued.token.prefix.is_empty() && issued.plain_text.starts_with(&issued.token.prefix));
    assert!(issued.token.prefix.len() < issued.plain_text.len());

    let found = tokens::authenticate_secret(&issued.plain_text).await?.unwrap();
    assert_eq!(found.id, issued.token.id);
    assert_eq!(found.user_id, "7");
    assert!(found.last_used_at.is_some());

    assert!(tokens::authenticate_secret("lpa_nonsense").await?.is_none());
    assert!(tokens::authenticate_secret("not-a-token").await?.is_none());
    assert!(tokens::authenticate_secret(&issued.token.token_hash).await?.is_none());

    Ok(())
}

#[laravel::test(app = tokens_panel)]
async fn abilities_follow_the_token_options(_app: Application) -> laravel::Result<()> {
    let open = AccessToken::issue(1, "Open").create().await?.token;
    assert!(open.can_write());
    assert!(open.allows_resource("posts") && open.allows_resource("anything"));

    let limited = AccessToken::issue(1, "Limited")
        .read_only()
        .resources(["posts", "tags"])
        .create()
        .await?
        .token;
    assert!(!limited.can_write());
    assert!(limited.allows_resource("posts") && limited.allows_resource("tags"));
    assert!(!limited.allows_resource("authors"));
    assert_eq!(limited.resource_slugs(), ["posts", "tags"]);

    let stored = tokens::authenticate_secret(&AccessToken::issue(1, "Again").read_only().create().await?.plain_text)
        .await?
        .unwrap();
    assert!(!stored.can_write());

    Ok(())
}

#[laravel::test(app = tokens_panel)]
async fn an_expired_token_does_not_authenticate(_app: Application) -> laravel::Result<()> {
    let expired = AccessToken::issue(1, "Old").expires_at(past()).create().await?;
    let fresh = AccessToken::issue(1, "New")
        .expires_in(Duration::from_secs(3600))
        .create()
        .await?;

    assert!(expired.token.is_expired());
    assert!(tokens::authenticate_secret(&expired.plain_text).await?.is_none());
    assert!(tokens::authenticate_secret(&fresh.plain_text).await?.is_some());

    Ok(())
}

#[laravel::test(app = tokens_panel)]
async fn revoking_deletes_only_the_owners_token(_app: Application) -> laravel::Result<()> {
    let issued = AccessToken::issue(1, "Mine").create().await?;

    assert!(!tokens::revoke(2, issued.token.id).await?);
    assert_eq!(tokens::list(1).await?.len(), 1);
    assert!(tokens::revoke(1, issued.token.id).await?);
    assert!(tokens::authenticate_secret(&issued.plain_text).await?.is_none());
    assert!(tokens::list(1).await?.is_empty());

    Ok(())
}

#[laravel::test(app = tokens_panel)]
async fn the_bearer_header_signs_in_the_token_owner(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let issued = AccessToken::issue(user.id, "Claude").create().await?;
    let expired = AccessToken::issue(user.id, "Old").expires_at(past()).create().await?;

    app.get("/whoami")
        .header("Authorization", format!("Bearer {}", issued.plain_text))
        .await
        .assert_ok()
        .assert_see(&user.email);
    app.get("/whoami")
        .header("Authorization", format!("Bearer {}", expired.plain_text))
        .await
        .assert_unauthorized();
    app.get("/whoami").await.assert_unauthorized();

    Ok(())
}

#[laravel::test(app = tokens_panel)]
async fn the_tokens_page_lists_only_my_tokens(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    AccessToken::issue(user.id, "Mine").create().await?;
    AccessToken::issue(other.id, "Theirs").create().await?;

    let response = app.get("/admin/access-tokens").acting_as(&user).await;
    let page = response.assert_inertia();
    assert_eq!(page.page().component, "admin/AccessTokens");
    page.equals("title", "Access tokens")
        .equals("table.rows.total", 1)
        .equals("table.rows.data.0.values.name", "Mine")
        .equals("form.fields.0.name", "name")
        .equals("action.url", "/admin/access-tokens");
    assert!(page.prop("table.rows.data.0.values.token_hash").is_none());

    let navigation = serde_json::to_string(&page.prop("admin.navigation").unwrap()).unwrap();
    assert!(navigation.contains("/admin/access-tokens"));

    Ok(())
}

#[laravel::test(app = tokens_panel)]
async fn a_token_is_created_and_revealed_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let response = app
        .post("/admin/access-tokens")
        .acting_as(&user)
        .from("/admin/access-tokens")
        .json(json!({ "name": "Claude", "read_only": true, "resources": ["posts"] }))
        .follow_redirects()
        .await;
    response
        .assert_inertia()
        .flash("accessToken.name", "Claude")
        .has_flash("accessToken.revealUrl")
        .missing_flash("accessToken.token");

    let stored = tokens::list(user.id).await?;
    assert_eq!(stored.len(), 1);
    assert!(!stored[0].can_write());
    assert!(stored[0].allows_resource("posts") && !stored[0].allows_resource("tags"));

    app.get("/admin/access-tokens")
        .acting_as(&user)
        .await
        .assert_inertia()
        .missing_flash("accessToken");

    Ok(())
}

#[laravel::test(app = tokens_panel)]
async fn a_token_needs_a_name(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/admin/access-tokens")
        .acting_as(&user)
        .json(json!({ "name": "" }))
        .await
        .assert_status(422);

    assert!(tokens::list(user.id).await?.is_empty());

    Ok(())
}

#[laravel::test(app = tokens_panel)]
async fn a_token_is_revoked_from_the_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let mine = AccessToken::issue(user.id, "Mine").create().await?;
    let theirs = AccessToken::issue(other.id, "Theirs").create().await?;

    app.post("/admin/access-tokens/actions/delete")
        .acting_as(&user)
        .json(json!({ "keys": [theirs.token.id] }))
        .await
        .assert_status(404);
    assert_eq!(tokens::list(other.id).await?.len(), 1);

    app.post("/admin/access-tokens/actions/delete")
        .acting_as(&user)
        .from("/admin/access-tokens")
        .json(json!({ "keys": [mine.token.id] }))
        .follow_redirects()
        .await
        .assert_ok();
    assert!(tokens::list(user.id).await?.is_empty());
    assert!(tokens::authenticate_secret(&mine.plain_text).await?.is_none());

    Ok(())
}

#[laravel::test(app = logged)]
async fn the_ui_writes_activity_entries(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/admin/posts")
        .acting_as(&user)
        .json(json!({ "title": "Hello" }))
        .await
        .assert_redirect();
    let post = Post::query().first().await?.unwrap();

    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&user)
        .json(json!({ "title": "Hello again" }))
        .await
        .assert_redirect();
    app.delete(format!("/admin/posts/{}", post.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    let log = entries().await?;
    let operations: Vec<_> = log.iter().map(|entry| entry.operation.as_str()).collect();
    assert_eq!(operations, ["create", "update", "delete"]);
    assert!(
        log.iter()
            .all(|entry| entry.source == "ui" && entry.resource == "posts")
    );
    assert!(
        log.iter()
            .all(|entry| entry.actor_id.as_deref() == Some(&user.id.to_string()))
    );
    assert!(
        log.iter()
            .all(|entry| entry.record_key.as_deref() == Some(&post.id.to_string()))
    );
    assert!(log.iter().all(|entry| entry.token_id.is_none()));
    assert_eq!(log[0].payload["title"], "Hello");
    assert_eq!(
        log[1].payload["changes"]["title"],
        json!({ "from": "Hello", "to": "Hello again" })
    );
    assert_eq!(log[2].payload["record"]["title"], "Hello again");

    Ok(())
}

#[laravel::test(app = logged)]
async fn table_actions_are_logged(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = create!(Post { title: "A" }).await?;
    let second = create!(Post { title: "B" }).await?;

    app.post("/admin/posts/actions/delete")
        .acting_as(&user)
        .json(json!({ "keys": [first.id] }))
        .await
        .assert_redirect();
    app.post("/admin/posts/actions/delete_bulk")
        .acting_as(&user)
        .json(json!({ "keys": [second.id] }))
        .await
        .assert_redirect();

    let log = entries().await?;
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].operation, "delete");
    assert_eq!(log[0].record_key.as_deref(), Some(first.id.to_string().as_str()));
    assert_eq!(log[1].operation, "delete_bulk");
    assert_eq!(log[1].payload["keys"], json!([second.id]));

    Ok(())
}

#[laravel::test(app = logged)]
async fn a_failed_write_is_not_logged(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/admin/posts")
        .acting_as(&user)
        .json(json!({ "title": "" }))
        .await
        .assert_status(422);

    assert!(entries().await?.is_empty());

    Ok(())
}

#[laravel::test(app = quiet)]
async fn a_panel_without_the_log_writes_nothing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/admin/posts")
        .acting_as(&user)
        .json(json!({ "title": "Hello" }))
        .await
        .assert_redirect();

    assert_eq!(Post::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = logged)]
async fn other_doors_record_their_own_entries(_app: Application) -> laravel::Result<()> {
    let token = AccessToken::issue(3, "Claude").create().await?.token;

    let entry = activity::record(
        NewActivity::mcp(&token, "posts", "update")
            .key(12)
            .actor_name("Ann")
            .payload(json!({ "title": "Hi", "password": "hunter2", "nested": { "api_token": "x" } })),
    )
    .await?;

    assert_eq!(entry.source, "mcp");
    assert_eq!(entry.actor_id.as_deref(), Some("3"));
    assert_eq!(entry.actor_name.as_deref(), Some("Ann"));
    assert_eq!(entry.token_id, Some(token.id));
    assert_eq!(entry.token_name.as_deref(), Some("Claude"));
    assert_eq!(entry.record_key.as_deref(), Some("12"));
    assert_eq!(entry.payload["title"], "Hi");
    assert_eq!(entry.payload["password"], "[redacted]");
    assert_eq!(entry.payload["nested"]["api_token"], "[redacted]");

    Ok(())
}

#[laravel::test(app = logged)]
async fn the_activity_page_lists_and_filters_entries(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let token = AccessToken::issue(user.id, "Claude").create().await?.token;
    NewActivity::ui("posts", "create").actor(user.id).record().await?;
    NewActivity::mcp(&token, "posts", "update").key(1).record().await?;
    NewActivity::mcp(&token, "tags", "custom_action").record().await?;

    let page = app.get("/admin/activity").acting_as(&user).await;
    let inertia = page.assert_inertia();
    assert_eq!(inertia.page().component, "admin/Activity");
    inertia
        .equals("table.rows.total", 3)
        .equals("table.rows.data.0.values.operation", "custom_action");

    let only_mcp = app.get("/admin/activity?filters[source]=mcp").acting_as(&user).await;
    only_mcp.assert_inertia().equals("table.rows.total", 2);

    let updates = app
        .get("/admin/activity?filters[operation]=update&filters[resource]=posts")
        .acting_as(&user)
        .await;
    updates.assert_inertia().equals("table.rows.total", 1);

    let navigation = serde_json::to_string(&inertia.prop("admin.navigation").unwrap()).unwrap();
    assert!(navigation.contains("/admin/activity"));

    Ok(())
}

fn gated() -> Application {
    builder(|panel| configure(panel).access_tokens_allowed_for(|user, _| async move { Ok(user.name == "Ann") }))
}

fn everyone() -> Application {
    builder(|panel| {
        configure(panel)
            .access_tokens()
            .activity_log_visible_to(|user, _| async move { Ok(user.name == "Boss") })
    })
}

#[laravel::test(app = tokens_panel)]
async fn the_secret_is_revealed_once_and_never_stored_in_the_session(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    let created = app
        .post("/admin/access-tokens")
        .acting_as(&user)
        .from("/admin/access-tokens")
        .json(json!({ "name": "Claude" }))
        .follow_redirects()
        .await;
    let page = created.assert_inertia();
    let url = page.page().flash["accessToken"]["revealUrl"]
        .as_str()
        .unwrap()
        .to_owned();
    let flashed = page.page().flash["accessToken"].to_string();
    let stored = tokens::list(user.id).await?.remove(0);
    assert!(!flashed.contains("lpa_"));
    assert!(!flashed.contains(&stored.token_hash));

    app.get(&url).acting_as(&other).await.assert_status(404);
    app.get(&url).acting_as(&user).await.assert_status(404);

    let again = app
        .post("/admin/access-tokens")
        .acting_as(&user)
        .from("/admin/access-tokens")
        .json(json!({ "name": "Second" }))
        .follow_redirects()
        .await;
    let inertia = again.assert_inertia();
    let url = inertia.page().flash["accessToken"]["revealUrl"]
        .as_str()
        .unwrap()
        .to_owned();
    let first = app.get(&url).acting_as(&user).await;
    first.assert_ok();
    let secret = first.json()["token"].as_str().unwrap().to_owned();
    assert!(tokens::authenticate_secret(&secret).await?.is_some());
    app.get(&url).acting_as(&user).await.assert_status(404);

    Ok(())
}

#[laravel::test(app = gated)]
async fn a_gate_decides_who_may_use_tokens(app: Application) -> laravel::Result<()> {
    let allowed = create!(User {
        name: "Ann",
        email: "ann@example.com",
        password: "secret"
    })
    .await?;
    let denied = User::factory().create().await?;

    app.get("/admin/access-tokens")
        .acting_as(&denied)
        .await
        .assert_status(403);
    app.post("/admin/access-tokens")
        .acting_as(&denied)
        .json(json!({ "name": "Nope" }))
        .await
        .assert_status(403);
    assert!(tokens::list(denied.id).await?.is_empty());

    app.get("/admin/access-tokens").acting_as(&allowed).await.assert_ok();

    Ok(())
}

#[laravel::test(app = logged)]
async fn token_creation_and_revocation_are_logged_without_the_secret(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/admin/access-tokens")
        .acting_as(&user)
        .json(json!({ "name": "Claude", "read_only": true }))
        .await
        .assert_redirect();
    let token = tokens::list(user.id).await?.remove(0);
    app.post("/admin/access-tokens/actions/delete")
        .acting_as(&user)
        .json(json!({ "keys": [token.id] }))
        .await
        .assert_redirect();

    let log = entries().await?;
    let operations: Vec<_> = log.iter().map(|entry| entry.operation.as_str()).collect();
    assert_eq!(operations, ["create", "revoke"]);
    assert!(
        log.iter()
            .all(|entry| entry.resource == "access-tokens" && entry.source == "ui")
    );
    assert!(
        log.iter()
            .all(|entry| entry.record_key.as_deref() == Some(&token.id.to_string()))
    );
    assert_eq!(log[0].payload["name"], "Claude");
    assert_eq!(log[0].payload["read_only"], true);
    let stored = serde_json::to_string(&log[0].payload).unwrap();
    assert!(!stored.contains(&token.token_hash));
    assert!(log[0].payload["prefix"].as_str().unwrap().len() < 20);

    Ok(())
}

#[laravel::test(app = logged)]
async fn a_user_sees_only_their_own_activity_by_default(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    NewActivity::ui("posts", "create").actor(user.id).record().await?;
    NewActivity::ui("posts", "update").actor(other.id).record().await?;
    NewActivity::ui("posts", "delete").actor(other.id).record().await?;

    app.get("/admin/activity")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("table.rows.total", 1)
        .equals("table.rows.data.0.values.operation", "create");

    Ok(())
}

#[laravel::test(app = everyone)]
async fn the_visibility_hook_lets_chosen_users_see_everything(app: Application) -> laravel::Result<()> {
    let boss = create!(User {
        name: "Boss",
        email: "boss@example.com",
        password: "secret"
    })
    .await?;
    let other = User::factory().create().await?;
    NewActivity::ui("posts", "update").actor(other.id).record().await?;
    NewActivity::ui("posts", "delete").actor(other.id).record().await?;

    app.get("/admin/activity")
        .acting_as(&boss)
        .await
        .assert_inertia()
        .equals("table.rows.total", 2);
    app.get("/admin/activity")
        .acting_as(&other)
        .await
        .assert_inertia()
        .equals("table.rows.total", 2);

    Ok(())
}
