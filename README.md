# Laravel Admin

[![Crates.io](https://img.shields.io/crates/v/laravel-admin.svg)](https://crates.io/crates/laravel-admin)
[![Documentation](https://img.shields.io/badge/docs-read-blue.svg)](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/README.md)
[![CI](https://github.com/Majkie/laravel-admin/actions/workflows/ci.yml/badge.svg)](https://github.com/Majkie/laravel-admin/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](https://github.com/Majkie/laravel-admin/blob/main/LICENSE.md)

An admin panel for [Laravel for Rust](https://laravel.com/rust/docs). You describe resources in Rust, and the panel serves their list, create, edit and view pages through Inertia and React.

![The posts resource of the playground application](https://raw.githubusercontent.com/Majkie/laravel-admin/main/art/posts-index.png)

```rust
use laravel_admin::{Form, Resource, Table, TextColumn, TextInput, Toggle, ToggleColumn};

pub struct PostResource;

impl Resource for PostResource {
    type Model = Post;
    type Input = PostInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required().max_length(255))
            .field(Toggle::make("featured"))
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("title").sortable().searchable())
            .column(ToggleColumn::make("featured"))
    }
}
```

## Features

- **Resources**: forms, tables, infolists and relation managers from one `Resource` trait, with generators that read your models and migrations.
- **Forms**: over twenty field types, sections, tabs and wizards, conditional and live fields, relationship selects, file uploads, rich text and Markdown.
- **Tables**: search, sorting, filters and a query builder, grouping, summaries, saved views, inline editing, reordering, cursor pagination and soft deletes.
- **Actions**: row, bulk and header actions with confirmation and form dialogs, queued CSV and XLSX export, and import.
- **Dashboards**: stat, chart and table widgets, lazy loading, filters and polling.
- **Users**: built-in login, password reset, profile and registration, policies through `can_*` hooks, and multi-tenancy by path, subdomain or custom domain.
- **More**: global search, flash, database and broadcast notifications, live updates and presence, access tokens, an activity log, an MCP server, an AI assistant, localization with RTL, theming with dark mode, multiple panels, and plugins.

## Requirements

- `laravel-rust` 0.2 with a database driver, and Rust 1.99 or newer
- The Inertia and React frontend of a new application (`laravel new`): React 19, Inertia 3 and Tailwind CSS 4

## Installation

Add the crate:

```sh
cargo add laravel-admin
```

Register the provider in `src/app.rs`, so the application has the panel's commands:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_admin::AdminServiceProvider::new(|panel| panel));
    })
```

Run the installer, migrate, and create a user:

```sh
laravel admin:install
laravel migrate
laravel make:admin-user
```

`admin:install` publishes the frontend packages into `resources/js/vendor/laravel-admin/` and installs them, creates the panel in `src/admin/mod.rs`, implements sign-in for your `User` model, and wires the styles, Inertia and the root view. It is safe to run again. [Getting started](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/getting-started.md) lists every change it makes.

Start the application with `laravel dev` and open `/admin`. Then generate your first resource:

```sh
laravel make:admin-resource Post
```

```rust
// src/admin/mod.rs
pub fn panel(panel: Panel) -> Panel {
    panel
        .path("/admin")
        .name("Admin")
        .login::<User>()
        .resource::<PostResource>()
}
```

## Documentation

The documentation ships with the crate, so it always matches the version you have installed. Start with [Getting started](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/getting-started.md), or browse [every page](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/README.md).

| Building | Screens | Users and access | Customization |
| --- | --- | --- | --- |
| [Resources](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/resources.md) | [Pages](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/pages.md) | [Authentication](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/auth.md) | [Theming](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/theming.md) |
| [Forms](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/forms.md) | [Dashboard](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/dashboard.md) | [Tenancy](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/tenancy.md) | [Localization and RTL](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/localization-and-rtl.md) |
| [Tables](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/tables.md) | [Global search](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/global-search.md) | [Access tokens and activity log](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/access-tokens-and-activity-log.md) | [Time zones](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/time-zones.md) |
| [Actions](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/actions.md) | [Notifications](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/notifications.md) | [MCP server](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/mcp.md) | [Multiple panels](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/multiple-panels.md) |
| [Infolists](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/infolists.md) | [Live updates](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/live.md) | [AI assistant](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/ai.md) | [Plugins](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/plugins.md) |
| [Relations](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/relations.md) | | | |

The crate also ships [agent skills](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/ai-agents.md) that teach coding agents how to build with the panel. `admin:install` adds them to `.agents/skills/`.

## Repository

This repository is the crate and a playground application that uses every feature.

| Location | Contents |
| --- | --- |
| `crates/laravel-admin/src` | The Rust crate |
| `crates/laravel-admin/packages` | The frontend packages `@laravel-admin/core` (framework-free logic) and `@laravel-admin/react` (components and pages), which ship inside the crate |
| `crates/laravel-admin/docs`, `skills` | The documentation and the agent skills |
| `src`, `resources`, `database` | The playground application; its resources, pages and widgets are in `src/admin` |
| `tests`, `e2e` | The playground's feature tests and Playwright tests |

### Running the playground

```sh
laravel key:generate
npm install
laravel migrate:fresh --seed
laravel dev
```

Open `/admin` and sign in with `admin@example.com` and `password`.

### Checks

```sh
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
npm run types:check && npm run check && npm test
npm run test:e2e
```

## Status

Laravel Admin is at version 0.1 and its API may change between minor versions. [Upgrading and known limitations](https://github.com/Majkie/laravel-admin/blob/main/crates/laravel-admin/docs/upgrading-and-known-limitations.md) lists what is not finished. The crate's SQL is tested on SQLite; PostgreSQL and MySQL are supported but less exercised.

This is a community package. It is not affiliated with or endorsed by Laravel.

## License

Laravel Admin is open-sourced software licensed under the [MIT license](https://github.com/Majkie/laravel-admin/blob/main/LICENSE.md).
