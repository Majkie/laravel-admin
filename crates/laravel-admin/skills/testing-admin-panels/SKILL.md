---
name: testing-admin-panels
description: Writes feature tests for Laravel Admin panels: index, create, edit and view pages, validation, actions, inline edits, authorization, live forms, widgets, tenancy isolation, MCP tools, and query counts. Use when adding or changing tests for anything under src/admin/, or when verifying an admin change.
---

# Testing Admin Panels

Consult `<admin-docs>/testing.md` (locate via `.agents/skills/building-admin-panels/scripts/docs-path.sh`) and follow the `testing-laravel-rust-apps` skill for the framework's test helpers, factories, and fakes.

A panel is an ordinary part of the application: request an admin URL and assert on the Inertia props or the database. The props are the contract—never assert on markup. Check sibling tests in `tests/` first and reuse their helpers.

## What to Test

Test what your application decided, not what the panel does for every resource:

- **Authorization** you wired into `can_*` hooks, page `can_view`, and action `authorize`—as an allowed user and as a denied one.
- **Custom actions**: the effect on the database, and that hidden or unauthorized records are refused.
- **Validation and conditional rules** you added (`required_when`, `unique`, custom `rule(..)`).
- **Live form logic** (`after_state_updated`, `depends_on`, `options_using`).
- **Custom pages, form pages, and widgets**: their props and their saves.
- **Tenant isolation** for every tenant-owned resource.

Do not test that a table paginates, sorts, or renders its columns; the crate's own tests cover routing and table mechanics.

## Pages

```rust
use app::models::{Post, User};
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn editors_see_only_published_posts_in_the_published_view(app: Application) -> laravel::Result<()> {
    let editor = User::factory().create().await?;
    Post::factory().count(2).create().await?;
    Post::factory().published().create().await?;

    app.get("/admin/posts?view=published")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("resource.slug", "posts")
        .equals("table.rows.total", 1)
        .scope("table.rows.data.0", |row| row.has("key").has("actions").has("values.title"));

    Ok(())
}

#[laravel::test]
async fn a_post_needs_a_title(app: Application) -> laravel::Result<()> {
    let editor = User::factory().create().await?;

    app.post("/admin/posts")
        .acting_as(&editor)
        .form([("status", "draft")])
        .await
        .assert_redirect();
    app.assert_database_count("posts", 0).await;

    app.post("/admin/posts")
        .acting_as(&editor)
        .form([("title", "Hello"), ("status", "draft")])
        .await
        .assert_redirect();
    app.assert_database_has("posts", json!({ "title": "Hello" })).await;

    Ok(())
}
```

| Page | Request | Useful props |
| --- | --- | --- |
| Index | `GET {panel}/{slug}` with `?search=..&sort=-title&filters[status]=draft&view=drafts&page=2` | `table.rows.data`, `table.rows.total`, `table.columns`, `table.filters`, `table.actions`, `table.bulkActions`, `table.headerActions` |
| Create / store | `GET {slug}/create`, `POST {slug}` | `form.fields`, `values` |
| Edit / update | `GET {slug}/{key}/edit`, `PUT {slug}/{key}` | `form.fields`, `values`, `breadcrumbs` |
| View | `GET {slug}/{key}` | `infolist` |
| Delete | `DELETE {slug}/{key}` | |
| Custom page | `GET {panel}/{page-slug}` | your `props`, `title`, `admin.navigation` |

- Assert validation failures with `assert_invalid(&["status"])` or `assert_invalid_messages(&[("status", "The Status field is required.")])`.
- A denied page or record is a 403 (`assert_forbidden()`); a record outside the table's scope or tenant is a 404.
- Admin components live in the npm package, so the framework's page-file check has nothing to find. Assert the component with `response.assert_inertia().page().component` instead of `.component("...")`.

## Actions

Actions are plain endpoints, `POST {slug}/actions/{name}`:

```rust
#[laravel::test]
async fn only_drafts_can_be_published(app: Application) -> laravel::Result<()> {
    let editor = User::factory().create().await?;
    let draft = Post::factory().create().await?;
    let live = Post::factory().published().create().await?;

    app.post("/admin/posts/actions/publish")
        .acting_as(&editor)
        .from("/admin/posts")
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_redirect_back();
    app.assert_database_has("posts", json!({ "id": draft.id, "status": "published" })).await;

    app.post("/admin/posts/actions/publish")
        .acting_as(&editor)
        .json(json!({ "keys": [live.id] }))
        .await
        .assert_forbidden();

    Ok(())
}
```

- Row and bulk actions post `{ "keys": [..] }`; a dialog form adds `"data": { .. }`; a header action posts no keys.
- An inline column edit posts `{ "key": .., "value": .. }` to `actions/column:{name}`.
- Assert the toast by following the redirect: `.follow_redirects().await.assert_inertia().flash("notifications.0.title", "Post published.")`.
- For jobs, mail, and notifications an action dispatches, use the framework's fakes (`queue::fake`, `mail::fake`).

## Live Forms

Post the form's state to `{slug}/form-state` (`{slug}/{key}/form-state` on edit) and assert on the JSON answer:

```rust
let answer: Value = app
    .post("/admin/posts/form-state")
    .header("Accept", "application/json")
    .json(json!({
        "state": { "title": "Hello World", "slug": "" },
        "previous": { "title": "" },
        "changed": ["title"],
    }))
    .await
    .assert_ok()
    .json();

assert_eq!(answer["state"], json!({ "slug": "hello-world" }));
```

## Widgets

Widgets are deferred props: load the page, then `page.load_deferred_props().await` before asserting on them.

## Tenancy

Build two tenants with their own users and rows, request `/admin/{slug}/...` as each user, and assert both directions:

```rust
app.get("/admin/acme/posts").acting_as(&alice).await.assert_inertia().equals("table.rows.total", 1);
app.get(format!("/admin/acme/posts/{}/edit", globex_post.id)).acting_as(&alice).await.assert_not_found();
app.get("/admin/globex/posts").acting_as(&alice).await.assert_not_found();
```

Add a `TenantQueryAudit` test that visits the pages with your own queries (dashboard widgets, navigation badges, custom pages):

```rust
#[laravel::test]
async fn no_admin_query_skips_the_tenant_filter(app: Application) -> laravel::Result<()> {
    TenantQueryAudit::start();

    app.get("/admin/acme").acting_as(&alice).await.assert_ok();
    app.get("/admin/acme/posts").acting_as(&alice).await.assert_ok();

    TenantQueryAudit::assert_clean();
    Ok(())
}
```

## Footguns

- **Query listeners are process-global.** Put `TenantQueryAudit` and query-count tests (`db::listen`) each in a test file of their own under `tests/`, never beside other tests, and run them with `cargo test --test <file>`.
- **Sign in for a `login::<User>()` panel** with `.acting_as(&user)`; an unauthenticated request redirects to the panel's login page. A `guest()` panel needs none.
- **Run queued work inline in tests** with `QUEUE_CONNECTION=sync` (exports, imports, password-reset mail), or fake the queue and assert the dispatch.
- **To test a resource that is not on the app's panel,** build a small application with its own `AdminServiceProvider` and pass it as `#[laravel::test(app = create_app)]`; see `testing.md`.
- **Keys in action payloads** may be numbers or strings; URLs always carry the record's key.

Run `cargo test <filter>` for the tests you touched, then the whole suite before finishing.
