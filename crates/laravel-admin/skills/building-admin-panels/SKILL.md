---
name: building-admin-panels
description: Builds and changes Laravel Admin panels in a Laravel for Rust application using the installed crate's Markdown documentation: the Panel and AdminServiceProvider, resources, navigation, infolists, relation managers, global search, and the generators. Use when adding or editing anything under src/admin/, registering resources or pages on a panel, or configuring panel features such as notifications, theming, localization, or MCP.
---

# Building Laravel Admin Panels

## 1. Consult the Installed Admin Docs

The `laravel-admin` crate bundles the Markdown documentation for the exact version this application depends on. Always check the relevant guide before using or changing an admin API—never guess from Filament, Nova, or other admin panels. The builders look similar and differ in the details.

Locate the docs directory for this project:

```sh
.agents/skills/building-admin-panels/scripts/docs-path.sh
```

Start with `<admin-docs>/README.md` for the table of contents, or open the guide you need directly:

| Topic | Guide |
| --- | --- |
| Install, first panel, frontend wiring, generators | `getting-started.md` |
| The `Resource` trait, navigation, authorization hooks | `resources.md` |
| Fields, layouts, conditions, live fields, uploads | `forms.md` |
| Columns, filters, search, pagination, grouping, views | `tables.md` |
| Row, bulk and header actions, export, import, soft deletes | `actions.md` |
| View page entries | `infolists.md` |
| Relation managers, attach/detach, nested resources | `relations.md` |
| Custom pages, form pages, resource pages | `pages.md` |
| Widgets, lazy widgets, dashboard filters | `dashboard.md` |
| Login, password reset, profile, registration | `auth.md` |
| Tenants, ownership, tenant-aware queries | `tenancy.md` |
| Access tokens, activity log, MCP server | `access-tokens-and-activity-log.md`, `mcp.md` |
| AI assistant sidebar | `ai.md` |
| Toasts, the inbox, broadcasting | `notifications.md` |
| Command palette | `global-search.md` |
| Languages, RTL, theming, time zones | `localization-and-rtl.md`, `theming.md`, `time-zones.md` |
| Several panels, plugins | `multiple-panels.md`, `plugins.md` |
| Query costs, testing, upgrading | `performance.md`, `testing.md`, `upgrading-and-known-limitations.md` |

The admin panel sits on top of Laravel for Rust: models, input structs, validation rules, policies, queues, and tests are the framework's. Use the `writing-laravel-rust-apps` skill and its docs for those.

## 2. Where Things Live

| Thing | Location |
| --- | --- |
| Panel configuration (`AdminServiceProvider`, `Panel`) | `src/app.rs` |
| Resources, pages, widgets, plugins | `src/admin/`, one file per resource or domain, re-exported from `src/admin/mod.rs` |
| A resource's `Input` struct and its actions | The resource's file (e.g., `src/admin/posts.rs`) |
| Models and policies the resources use | `src/models/` |
| React components for custom pages | `resources/js/pages/admin/` |
| Custom field, column, widget, and hook components | `resources/js/`, registered once from `resources/js/app.tsx` |
| Your language files | `lang/{locale}.json` |
| Admin feature tests | `tests/` |

Name the file after the resource's table (`src/admin/posts.rs` holds `PostResource` and `PostInput`). Group closely related small resources or pages in one file (`countries.rs` holding `CountryResource` and `CityResource`) rather than creating a folder per type. Check sibling files in `src/admin/` first and match their patterns.

## 3. The Panel

A panel is one `Panel` value built inside `AdminServiceProvider::new` in `src/app.rs`. Everything is registered explicitly—nothing is auto-discovered:

```rust
providers.add(AdminServiceProvider::new(|panel: Panel| {
    panel
        .path("/admin")
        .name("Acme Admin")
        .login::<User>()
        .navigation_groups(["Content", "People", "Settings"])
        .resource::<PostResource>()
        .resource::<AuthorResource>()
        .page::<Reports>()
        .form_page::<Settings>()
}));
```

- A panel is protected by default. `login::<User>()` serves the built-in auth pages, `guest()` opens it to everyone, and with neither it sits behind the framework's `Authenticate` middleware. See the `admin-auth-and-tenancy` skill.
- Features that store data (`database_notifications*`, `access_tokens`, `mcp*`, `activity_log`, `saved_views`, a resource with `ImportAction`) register their own migrations when enabled. Run `laravel migrate` after turning one on.
- Admin routes must run the application's `HandleInertiaRequests` middleware, as the `web` group does.

## 4. Generators

Prefer the generators to writing a resource from scratch, then edit the result:

```sh
laravel make:admin-resource Post          # src/admin/posts.rs from the model's columns and migrations
laravel make:admin-resource Post --view   # also a read-only view page with an infolist
laravel make:admin-page Billing           # src/admin/billing.rs and resources/js/pages/admin/Billing.tsx
laravel make:admin-widget Revenue         # src/admin/revenue_widget.rs exporting revenue_widget() -> LazyWidget
```

In an application without the panel, follow the installation steps in `getting-started.md`: add the crate, register `AdminServiceProvider`, and run `laravel admin:install`. `laravel make:admin-user` creates a user who can sign in.

The frontend packages `@laravel-admin/core` and `@laravel-admin/react` are published into `resources/js/vendor/laravel-admin/`. Never edit that directory: `laravel admin:publish` replaces it after the crate is upgraded. Override a built-in page by creating a file with the same name under `resources/js/pages/admin/`.

All take `--dry-run` (print instead of writing) and `--force` (overwrite). Each adds the `mod`/`pub use` lines to `src/admin/mod.rs` and prints the line to add to the panel (`.resource::<PostResource>()`)—registering on the panel is your job. Use `cargo run -- <command>` if the `laravel` CLI is not installed.

## 5. Resources

A resource binds a model to a form, a table, and a typed input, and decides who may do what:

```rust
// src/admin/posts.rs
use laravel::db::{Builder, Direction};
use laravel::http::Request;
use laravel_admin::{
    BadgeColumn, DateColumn, DeleteAction, EditAction, Form, Relation, Resource, Select, SelectFilter, Table,
    TextColumn, TextInput, ViewAction,
};

use crate::models::{Author, Post, PostPolicy};

pub struct PostResource;

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct PostInput {
    pub title: String,
    pub status: String,
    pub author_id: Option<i64>,
}

impl Resource for PostResource {
    type Model = Post;
    type Input = PostInput;

    fn navigation_group() -> Option<String> {
        Some("Content".into())
    }

    fn navigation_icon() -> Option<String> {
        Some("file".into())
    }

    async fn can_update(request: &Request, post: &Post) -> laravel::Result<bool> {
        request.can(PostPolicy::update, post).await
    }

    async fn can_delete(request: &Request, post: &Post) -> laravel::Result<bool> {
        request.can(PostPolicy::delete, post).await
    }

    fn form(form: Form) -> Form {
        form.columns(2)
            .field(TextInput::make("title").required().max_length(255).column_span_full())
            .field(Select::make("status").required().options([("draft", "Draft"), ("published", "Published")]))
            .field(Select::make("author_id").relationship::<Author>("name"))
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("title").sortable().searchable())
            .column(BadgeColumn::make("status").colors([("draft", "gray"), ("published", "green")]))
            .column(TextColumn::make("author_id").label("Author").relationship::<Author>("name"))
            .column(DateColumn::make("created_at").since().sortable())
            .filter(SelectFilter::make("status").options([("draft", "Draft"), ("published", "Published")]))
            .actions([ViewAction::make(), EditAction::make(), DeleteAction::make()])
            .default_sort("created_at", Direction::Desc)
    }

    fn has_view() -> bool {
        true
    }

    fn view_query(query: Builder<Post>) -> Builder<Post> {
        query.with((Post::author, Post::tags))
    }
}
```

This serves the index, create, and edit pages under `/admin/posts` (plus `/admin/posts/{key}` with `has_view`). Details are in the `admin-forms` and `admin-tables-and-actions` skills.

### Rules That Matter

- **Form field names, input field names, and model columns must match.** The form validates by its own rules first; only the fields the `Input` declares fill the model. A form field missing from the input is validated and then dropped.
- **Authorization defaults are permissive.** Every `can_*` hook (`can_view_any`, `can_view`, `can_create`, `can_update`, `can_delete`, `can_delete_any`, restore and force-delete variants) defaults to `true`, and nothing resolves a policy for you. Call the policy from the hook: `request.can(PostPolicy::delete, post).await`. A resource without overrides is fully open to whoever reaches the panel.
- **Per-row hooks must not query.** `can_delete`, `can_update`, and action `authorize`/`visible` closures run for each listed row. Compare the model's own fields, or eager-load what they need.
- **Keep `navigation_badge` to one cheap query.** It runs on every full page load of every admin page.
- **Slugs are unique per panel.** `slug()` defaults to the table name; two resources over one model need different slugs, and a collision panics at boot.
- **Non-nullable booleans are `Sometimes<bool>` on the input** (`laravel::validation::Sometimes`), so a form that omits the value does not overwrite it. Use `Option<T>` for nullable columns.
- **In a panel with tenancy,** query with `laravel_admin::tenancy::query::<M>()` instead of `M::query()` in your own hooks, widgets, and actions, and declare the tenant column on the input (`pub team_id: Option<i64>`).

### Navigation

Set `navigation_group`, `navigation_icon`, `navigation_sort`, `navigation_label`, `navigation_parent` (the *slug* of another resource or page, one level only), `navigation_badge`, and `show_in_navigation` on the resource or page. Order groups with `Panel::navigation_groups([...])` and add plain links with `Panel::navigation_item(NavigationItem::make(label, url))`. Icons are names from the frontend icon registry (`file`, `users`, `tags`, `chart`, `settings`, ...); check `resources.md` and the `icons` registry in the `@laravel-admin/react` package (`src/icons.tsx`) rather than inventing names—an unknown name renders no icon.

`show_in_navigation` only hides the item. Deny access with `can_view_any`.

### View Pages & Infolists

Return `true` from `has_view()` for a read-only page; rows then link to it instead of the edit page. Without `infolist()` the entries are derived from the form. Entries read the serialized record by name, and `author.name` reads a relation that `view_query` must eager-load—a relation that was not loaded renders empty instead of running a query. See `infolists.md` for `TextEntry`, `BooleanEntry`, `ImageEntry`, and the rest.

### Relation Managers

Declare related tables shown on the parent's edit page from `relations()`:

```rust
fn relations() -> Vec<Relation> {
    vec![
        Relation::has_many::<PostResource>("author_id").nested(),
        Relation::belongs_to_many::<TagResource, _>(Author::tags),
    ]
}
```

The relation's table is the related resource's own `table()`. `belongs_to_many` gets Attach and Detach, which only link and unlink. `nested()` (has-many only; it panics for many-to-many) also serves the related resource under the parent's URL. The relation table needs the parent's `can_update`. See `relations.md`.

### Global Search

Every resource the user may view is searched by the command palette through its table's `searchable()` columns. Override `global_search(search: GlobalSearch<Model>)` to pick `attributes`, set `title_using`/`details_using`, narrow with `scope_using`, or opt out with `disabled()`. See `global-search.md`.

## 6. Panel Features

Check the guide before enabling one; each lists its requirements and gotchas.

- **Notifications:** `Notification::make().title("Saved").success().send()?` flashes a toast for the current user's next page. `send_to(&user)` stores it in the inbox and needs `database_notifications()` plus a panel user with an `id`. See `notifications.md`.
- **Theming:** builder methods on the panel (`colors`, `radius`, `density`, `font`, `dark_mode`, `brand_logo`). Do not edit stylesheets for what a builder covers. See `theming.md`.
- **Localization:** `locale`, `locales`, and JSON files in `lang/`. Default labels translate through `resources.{slug}.fields.{name}` and `fields.{name}` keys; use `laravel_admin::trans` for your own strings. See `localization-and-rtl.md`.
- **Time zones:** timestamps are stored as UTC; `panel.timezone("Europe/Berlin")` or `browser_timezone()` chooses how they are shown and filtered. See `time-zones.md`.
- **MCP, access tokens, activity log:** `access_tokens()`, `activity_log()`, `mcp()`. Flag dangerous actions with `Action::destructive()`; narrow a resource with `Resource::mcp`. See `mcp.md`.
- **AI assistant:** `.ai()` (or `.ai_with(|ai| ..)`) adds a chat sidebar that works through the same tools as MCP, so `Resource::mcp` governs it too, without `.mcp()` or tokens. It needs a provider key such as `ANTHROPIC_API_KEY` (offer several models with `.models([AiModel::new(..)..])`; the user picks one per message) and runs `laravel migrate` for `admin_ai_conversations`. Writes are approved by the user in the UI. See `ai.md`.
- **Several panels and plugins:** every panel after the first needs its own `id` and `path` or `domain`. Package shared resources and frontend registrations as a `Plugin`. See `multiple-panels.md` and `plugins.md`.

## 7. Verify

Follow the `testing-admin-panels` skill: request the admin URL in a feature test and assert on the Inertia props. After frontend changes run `npm run types:check` and `npm run build`.
