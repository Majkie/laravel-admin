# Testing

A panel is an ordinary part of the application, so you test it with the framework's HTTP testing helpers: request a URL, assert on the Inertia props. The playground's `tests/` directory is the reference; every example here is lifted from it. For the framework's own testing tools see its Testing guide.

## A test application

The default `#[laravel::test]` application comes from `src/testing.rs`. For tests of a resource that is not in your app's panel, build a small one:

```rust
laravel::db::migrations!(fn migrations = "database/migrations");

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
                    .resource::<PostResource>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

#[laravel::test(app = create_app)]
async fn it_lists_posts(app: Application) -> laravel::Result<()> {
    app.get("/admin/posts").await.assert_inertia().equals("resource.slug", "posts");
    Ok(())
}
```

A `guest()` panel needs no sign-in, so tests keep plain `/admin/...` URLs. Use `.acting_as(&user)` on a request to test as a user, and the panel's real `login::<User>()` to test the login pages (`tests/admin_login.rs`).

The crate's own tests (`crates/laravel-admin/tests`) run against an in-crate panel with a single `Page` or a standalone `Form`, which is the pattern for testing a custom field or form logic without a database (`wizard.rs`, `reactive_form.rs`, `fields.rs`).

## Index, create and edit pages

```rust
#[laravel::test]
async fn the_index_serves_a_table_with_pagination(app: Application) -> laravel::Result<()> {
    Post::factory().count(20).create().await?;

    app.get("/admin/posts")
        .await
        .assert_inertia()
        .equals("resource.slug", "posts")
        .equals("table.rows.total", 20)
        .has_count("table.rows.data", 15)
        .scope("table.rows.data.0", |row| row.has("key").has("actions").has("values.title"));

    app.get("/admin/posts?page=2").await.assert_inertia().has_count("table.rows.data", 5);
    Ok(())
}
```

Useful props: `table.rows.data`, `table.rows.total`, `table.columns`, `table.filters`, `table.actions`, `table.bulkActions`, `table.headerActions`, `form.fields`, `values`, `action`, `breadcrumbs`, `admin.navigation`. Table filters and the query builder are driven by query parameters: `?search=..&sort=-title&filters[status]=draft&view=drafts&page=2`.

```rust
app.post("/admin/posts").form([("body", "No title")]).await.assert_redirect();
app.assert_database_count("posts", 0).await;

app.post("/admin/posts")
    .form([("title", "Hello"), ("status", "draft")])
    .await
    .assert_redirect();
app.assert_database_has("posts", json!({ "title": "Hello" })).await;
```

Validation failures are asserted with `assert_invalid_messages(&[("status", "The Status field is required.")])`.

## Actions

Actions are plain endpoints, `POST {resource}/actions/{name}`:

```rust
app.post("/admin/posts/actions/publish")
    .from("/admin/posts?page=1")
    .json(json!({ "keys": [draft.id] }))
    .await
    .assert_redirect_back();
assert_eq!(status_of(&draft).await?, "published");

app.post("/admin/posts/actions/publish")
    .json(json!({ "keys": [live.id] }))
    .await
    .assert_forbidden();
```

A dialog form travels as `{ "keys": [..], "data": { .. } }`. A header action posts no keys. An inline column edit posts to `actions/column:{name}` with `{ "key": .., "value": .. }`. Assert the toast that follows with `.follow_redirects()` and the `toast` flash, or fake notifications in your own tests.

## Live forms

A form's live endpoint is a JSON handler. The crate's tests mount `form.state_update(request)` at a test route and post `{ state, previous, changed, validate }` (see `crates/laravel-admin/tests/reactive_form.rs` and `wizard.rs`), asserting on the `LiveResponse`. For a resource, post to `{resource}/form-state` directly.

## MCP

```rust
async fn rpc(app: &Application, secret: &str, method: &str, params: Value) -> Value {
    app.post("/admin/mcp")
        .header("Authorization", format!("Bearer {secret}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
        .await
        .assert_ok()
        .json()
}

let secret = AccessToken::issue(user.id, "Claude").create().await?.plain_text;
let result = rpc(&app, &secret, "tools/call", json!({ "name": "list_records", "arguments": { "resource": "posts" } })).await;
```

`result["result"]["structuredContent"]` holds the payload and `isError` tells failures. See `tests/mcp_resources.rs`.

## Tenancy

`TenantQueryAudit::start()` before the requests and `assert_clean()` after verifies that no tenant-owned query lacked the tenant filter; see [Tenancy](tenancy.md#tenantqueryaudit). Build the tenant world with the model factories and `create!` (`tests/tenancy_support/mod.rs`), request `/admin/{slug}/...` as each user, and assert that a tenant's URL returns 404 for users outside it.

## Query counts

```rust
static QUERIES: Mutex<Vec<String>> = Mutex::new(Vec::new());

db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));
```

Put such tests in a binary of their own (one file in `tests/`): the listener sees every query of the process, so other tests running alongside would be counted. Run it alone with `cargo test --test query_counts`. See `tests/query_counts.rs` for helpers (`queries()`, `selects_from(&queries, "authors")`), and `page.load_deferred_props().await` to run a page's deferred widgets and then count their queries.

## Time and queues

Set `QUEUE_CONNECTION=sync` in the test environment so exports, imports and password-reset emails run inline; `MAIL_MAILER=log` or the framework's `mail::fake` captures mail (`tests/admin_login.rs` asserts the `ResetPasswordEmail`). `BROADCAST_CONNECTION=discard` (the playground default for tests) turns broadcasts off; the broadcast tests set `reverb` explicitly (`tests/admin_notifications_broadcast.rs`).

## Gotchas

- Admin components live in the npm package, so the framework's page-file check of `component()` has nothing to find; the playground asserts on `assert_inertia().page().component` instead.
- A query listener is global: never mix query-count tests with others in one test binary.
- Test only app behavior: the panel's own routing and table logic are covered by the crate's tests.
