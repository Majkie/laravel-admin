use app::models::{Post, Tag, User};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel_admin::activity::ActivityEntry;
use laravel_admin::tokens::AccessToken;
use serde_json::{Value, json};

async fn editor() -> laravel::Result<User> {
    User::factory().create().await
}

async fn edit_version(app: &Application, user: &User, post: &Post) -> String {
    let response = app.get(format!("/admin/posts/{}/edit", post.id)).acting_as(user).await;
    response
        .assert_inertia()
        .prop("version")
        .and_then(Value::as_str)
        .expect("the edit page exposes a version")
        .to_owned()
}

async fn save(app: &Application, user: &User, post: &Post, body: Value) -> TestResponse {
    app.put(format!("/admin/posts/{}", post.id))
        .from(&format!("/admin/posts/{}/edit", post.id))
        .acting_as(user)
        .json(body)
        .await
}

async fn submit(app: &Application, user: &User, post: &Post, title: &str, version: &str) -> TestResponse {
    app.put(format!("/admin/posts/{}", post.id))
        .from(&format!("/admin/posts/{}/edit", post.id))
        .acting_as(user)
        .form([("title", title), ("status", "draft"), ("_version", version)])
        .await
}

async fn mcp_token() -> laravel::Result<String> {
    let user = editor().await?;
    Ok(AccessToken::issue(user.id, "Claude").create().await?.plain_text)
}

async fn call(app: &Application, secret: &str, tool: &str, arguments: Value) -> Value {
    let reply: Value = app
        .post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": arguments } }))
        .await
        .assert_ok()
        .json();
    reply["result"].clone()
}

#[laravel::test]
async fn the_edit_page_exposes_the_record_version(app: Application) -> laravel::Result<()> {
    let user = editor().await?;
    let post = create!(Post {
        title: "Hello",
        status: "draft"
    })
    .await?;

    let version = edit_version(&app, &user, &post).await;
    assert_eq!(version.len(), 16);
    assert_eq!(edit_version(&app, &user, &post).await, version);
    Ok(())
}

#[laravel::test]
async fn a_save_with_the_current_version_goes_through(app: Application) -> laravel::Result<()> {
    let user = editor().await?;
    let post = create!(Post {
        title: "Hello",
        status: "draft"
    })
    .await?;
    let version = edit_version(&app, &user, &post).await;

    save(
        &app,
        &user,
        &post,
        json!({ "title": "Changed", "status": "draft", "_version": version }),
    )
    .await
    .assert_redirect();

    assert_eq!(Post::find_or_fail(post.id).await?.title, "Changed");
    Ok(())
}

#[laravel::test]
async fn a_save_without_a_version_still_goes_through(app: Application) -> laravel::Result<()> {
    let user = editor().await?;
    let post = create!(Post {
        title: "Hello",
        status: "draft"
    })
    .await?;

    save(&app, &user, &post, json!({ "title": "Changed", "status": "draft" }))
        .await
        .assert_redirect();

    assert_eq!(Post::find_or_fail(post.id).await?.title, "Changed");
    Ok(())
}

#[laravel::test]
async fn a_stale_version_is_refused_and_the_edit_page_reloads_fresh(app: Application) -> laravel::Result<()> {
    let user = editor().await?;
    let post = create!(Post {
        title: "Hello",
        status: "draft"
    })
    .await?;
    let stale = edit_version(&app, &user, &post).await;

    save(&app, &user, &post, json!({ "title": "Theirs", "status": "draft" }))
        .await
        .assert_redirect();

    submit(&app, &user, &post, "Mine", &stale)
        .await
        .assert_redirect_back_with_errors(&["_version"]);
    assert_eq!(Post::find_or_fail(post.id).await?.title, "Theirs");

    let page = app
        .put(format!("/admin/posts/{}", post.id))
        .from(&format!("/admin/posts/{}/edit", post.id))
        .acting_as(&user)
        .form([("title", "Mine"), ("status", "draft"), ("_version", stale.as_str())])
        .follow_redirects()
        .await;
    let inertia = page.assert_inertia();
    assert_eq!(
        inertia.prop("errors"),
        Some(&json!({ "_version": "This record was changed by someone else after you opened it." }))
    );
    assert_eq!(inertia.prop("values.title"), Some(&json!("Theirs")));
    assert_ne!(inertia.prop("version").and_then(Value::as_str), Some(stale.as_str()));
    Ok(())
}

#[laravel::test]
async fn the_version_follows_fields_and_many_to_many_relations(app: Application) -> laravel::Result<()> {
    let user = editor().await?;
    let post = create!(Post {
        title: "Hello",
        status: "draft"
    })
    .await?;
    let tag = create!(Tag { name: "rust" }).await?;
    let first = edit_version(&app, &user, &post).await;

    save(
        &app,
        &user,
        &post,
        json!({ "title": "Hello", "status": "draft", "tags": [tag.id] }),
    )
    .await
    .assert_redirect();
    let with_tag = edit_version(&app, &user, &post).await;
    assert_ne!(with_tag, first);

    save(
        &app,
        &user,
        &post,
        json!({ "title": "Renamed", "status": "draft", "tags": [tag.id] }),
    )
    .await
    .assert_redirect();
    assert_ne!(edit_version(&app, &user, &post).await, with_tag);
    Ok(())
}

#[laravel::test]
async fn a_stale_relation_change_is_refused(app: Application) -> laravel::Result<()> {
    let user = editor().await?;
    let post = create!(Post {
        title: "Hello",
        status: "draft"
    })
    .await?;
    let tag = create!(Tag { name: "rust" }).await?;
    let stale = edit_version(&app, &user, &post).await;

    post.tags().attach(tag.id).await?;

    submit(&app, &user, &post, "Mine", &stale)
        .await
        .assert_redirect_back_with_errors(&["_version"]);
    assert_eq!(Post::find_or_fail(post.id).await?.title, "Hello");
    Ok(())
}

#[laravel::test]
async fn the_version_is_not_written_to_the_activity_log(app: Application) -> laravel::Result<()> {
    let user = editor().await?;
    let post = create!(Post {
        title: "Hello",
        status: "draft"
    })
    .await?;
    let version = edit_version(&app, &user, &post).await;

    save(
        &app,
        &user,
        &post,
        json!({ "title": "Changed", "status": "draft", "_version": version }),
    )
    .await
    .assert_redirect();

    let entries = ActivityEntry::query().get().await?;
    assert_eq!(entries.len(), 1);
    assert!(!entries[0].payload.to_string().contains("_version"));
    assert_eq!(
        entries[0].payload["changes"]["title"],
        json!({ "from": "Hello", "to": "Changed" })
    );
    Ok(())
}

#[laravel::test]
async fn get_record_returns_the_version_update_record_checks(app: Application) -> laravel::Result<()> {
    let secret = mcp_token().await?;
    let post = create!(Post {
        title: "Hello",
        status: "draft"
    })
    .await?;

    let read = call(
        &app,
        &secret,
        "get_record",
        json!({ "resource": "posts", "key": post.id }),
    )
    .await;
    let version = read["structuredContent"]["version"]
        .as_str()
        .expect("version")
        .to_owned();
    assert_eq!(version.len(), 16);

    let first = call(
        &app,
        &secret,
        "update_record",
        json!({ "resource": "posts", "key": post.id, "version": version, "data": { "title": "First" } }),
    )
    .await;
    assert_eq!(first["isError"], false, "{first}");
    let next = first["structuredContent"]["record"]["version"]
        .as_str()
        .expect("version");
    assert_ne!(next, version);
    let reread = call(
        &app,
        &secret,
        "get_record",
        json!({ "resource": "posts", "key": post.id }),
    )
    .await;
    assert_eq!(reread["structuredContent"]["version"], next);

    let stale = call(
        &app,
        &secret,
        "update_record",
        json!({ "resource": "posts", "key": post.id, "version": version, "data": { "title": "Second" } }),
    )
    .await;
    assert_eq!(stale["isError"], true);
    assert_eq!(stale["structuredContent"]["error"], "conflict");
    assert!(
        stale["structuredContent"]["message"]
            .as_str()
            .unwrap()
            .contains("get_record")
    );
    assert_eq!(Post::find_or_fail(post.id).await?.title, "First");

    let unversioned = call(
        &app,
        &secret,
        "update_record",
        json!({ "resource": "posts", "key": post.id, "data": { "title": "Third" } }),
    )
    .await;
    assert_eq!(unversioned["isError"], false, "{unversioned}");
    assert_eq!(Post::find_or_fail(post.id).await?.title, "Third");
    Ok(())
}

#[laravel::test]
async fn create_record_returns_a_version(app: Application) -> laravel::Result<()> {
    let secret = mcp_token().await?;

    let created = call(
        &app,
        &secret,
        "create_record",
        json!({ "resource": "posts", "data": { "title": "Fresh", "status": "draft" } }),
    )
    .await;
    assert_eq!(created["isError"], false, "{created}");
    assert_eq!(
        created["structuredContent"]["record"]["version"].as_str().map(str::len),
        Some(16)
    );
    Ok(())
}
