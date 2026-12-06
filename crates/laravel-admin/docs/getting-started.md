# Getting started

An admin panel is one `Panel` value registered through `AdminServiceProvider`. The Rust crate serves Inertia pages; the `@laravel-admin/react` package renders them.

## Installation

The panel installs into a Laravel for Rust application that uses the Inertia and React starter (`laravel new`). It needs `laravel-rust` 0.2 with one of its database drivers.

1. Add the crate:

    ```sh
    cargo add laravel-admin
    ```

2. Register the provider in `src/app.rs`. The crate's commands, `admin:install` included, exist once the provider does:

    ```rust
    Application::configure()
        .with_providers(|providers| {
            providers.add(laravel_admin::AdminServiceProvider::new(|panel| panel));
        })
    ```

3. Run the installer:

    ```sh
    laravel admin:install
    ```

4. Migrate, create a user, and open `/admin`:

    ```sh
    laravel migrate
    laravel make:admin-user
    laravel dev
    ```

### What the installer does

`admin:install` is safe to run again: it skips every step that is already done, and it lists the steps it could not do because a file no longer looks like a new application's.

| Step | Change |
| --- | --- |
| Frontend packages | Copies `@laravel-admin/core` and `@laravel-admin/react` to `resources/js/vendor/laravel-admin/` and adds them to `package.json` with your package manager (npm, pnpm, Yarn or Bun, chosen by the lockfile). |
| The panel | Creates `src/admin/mod.rs` with `pub fn panel(panel: Panel) -> Panel`, declares `pub mod admin;` in `src/lib.rs`, and points the provider in `src/app.rs` at `admin::panel`. |
| Sign-in | Implements [`Account`](auth.md#the-account-trait) for the `User` model in `src/models/user.rs`, so the panel can call `.login::<User>()`. |
| Styles | Adds `@import '@laravel-admin/react/styles.css';` to `resources/css/app.css`. |
| Inertia | Passes `adminLayout` and `resolveAdminPage` to `createInertiaApp` in `resources/js/app.tsx`. |
| The root view | Loads only `resources/js/app.tsx` in `resources/views/app.html`, because the panel's pages are not files of the application, and adds the script that applies the stored light or dark theme before the page paints. |
| Agent skills | Installs the [agent skills](ai-agents.md) into `.agents/skills/`. |

Flags: `--no-npm` (print the package manager command instead of running it), `--no-skills`, `--root <dir>`.

Commit `resources/js/vendor/laravel-admin/`. The packages are TypeScript sources that your bundler compiles with the rest of the application, and they always match the crate in `Cargo.lock`. After upgrading the crate, publish them again with `laravel admin:publish`.

## A first panel

The installer leaves you with this panel in `src/admin/mod.rs`:

```rust
use laravel_admin::Panel;

use crate::models::User;

pub fn panel(panel: Panel) -> Panel {
    panel.path("/admin").name("Admin").login::<User>()
}
```

Written out by hand, the whole wiring is:

```rust
use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};
use laravel_admin::{AdminServiceProvider, Panel};

use crate::admin::TagResource;
use crate::http::middleware::HandleInertiaRequests;
use crate::models::User;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel: Panel| {
                panel
                    .path("/admin")
                    .name("My Admin")
                    .login::<User>()
                    .resource::<TagResource>()
            }));
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}
```

Visit `/admin`. Without `.login::<User>()` the panel is behind the framework's own `Authenticate` middleware; with `.guest()` it is open to everyone. See [Authentication](auth.md).

## A first resource

A resource ties a model to a form, a table and an input type.

```rust
use laravel_admin::{ColorColumn, ColorPicker, Form, Resource, Table, TextColumn, TextInput};

use crate::models::Tag;

pub struct TagResource;

#[laravel::input(fills = Tag)]
#[validate(anyone)]
pub struct TagInput {
    pub name: String,
    pub color: Option<String>,
}

impl Resource for TagResource {
    type Model = Tag;
    type Input = TagInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required().max_length(255))
            .field(ColorPicker::make("color"))
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("id").label("ID").sortable())
            .column(TextColumn::make("name").sortable().searchable())
            .column(ColorColumn::make("color"))
    }
}
```

This gives you `/admin/tags` (list with search, sort, pagination), `/admin/tags/create` and `/admin/tags/{id}/edit`, with edit and delete actions on each row and a bulk delete.

The `Input` type is the framework's typed request body (`#[laravel::input(fills = Model)]`, see the framework's validation docs). The form's field names must match the input's field names. The form validates by its own rules first; the input type is what fills the model.

## Commands

The provider registers the crate's commands.

| Command | Does |
| --- | --- |
| `laravel admin:install` | Installs the panel into the application. See [Installation](#installation). |
| `laravel admin:publish` | Copies the frontend packages to `resources/js/vendor/laravel-admin/` again. Run it after upgrading the crate. |
| `laravel admin:skills` | Installs or updates the [agent skills](ai-agents.md). |
| `laravel make:admin-user` | Creates a user through [`Account::register`](auth.md#the-account-trait). Asks for the name, email address and password, or takes `--name`, `--email` and `--password`; `--panel <id>` picks the panel when there are several. |
| `laravel make:admin-resource Post` | Writes `src/admin/posts.rs`, and a `mod`/`pub use` line in `src/admin/mod.rs`. |
| `laravel make:admin-page Billing` | Writes `src/admin/billing.rs` and `resources/js/pages/admin/Billing.tsx`. |
| `laravel make:admin-widget Revenue` | Writes `src/admin/revenue_widget.rs` exporting `revenue_widget() -> LazyWidget`. |

Flags shared by the three generators: `--force` (overwrite), `--dry-run` (print instead of writing), `--root <dir>` (the application's root, default `.`).
`make:admin-resource` also takes `--view` (add a read-only view page and an infolist) and `--model <path>` (the model's source file when it is not `src/models/<name>.rs`).

`make:admin-resource` parses the model's source file and the migrations in `database/migrations` to choose fields: `bool` becomes a `Toggle` and `ToggleColumn`, dates become pickers, a `*_id` column whose model exists in `src/models` becomes a `Select::relationship`, and string lengths from the migration become `max_length`. In an app where some model has a `team_id` or `tenant_id` column, a resource for a model without one gets a resource that opts out of tenant scoping (`scoped_to_tenant() -> false`, the same as `without_tenant_scope() -> true`). The output is formatted with `rustfmt` when it is installed.

Each generator prints the line to add to the panel, for example `.resource::<PostResource>()`. Registering is not automatic.

## Frontend

The panel's pages live in the package `@laravel-admin/react`, with the framework-free logic in `@laravel-admin/core`. Both ship inside the crate. `admin:install` copies them to `resources/js/vendor/laravel-admin/` and wires them as below; this section is the reference for doing it by hand.

`package.json`:

```json
{
    "dependencies": {
        "@laravel-admin/core": "file:resources/js/vendor/laravel-admin/core",
        "@laravel-admin/react": "file:resources/js/vendor/laravel-admin/react"
    }
}
```

The packages need `@inertiajs/react` 3, `react` and `react-dom` 19 and `tailwindcss` 4, which a new application already has.

`resources/css/app.css`:

```css
@import 'tailwindcss';
@import '@laravel-admin/react/styles.css';

@source '../js';
```

`resources/js/app.tsx`:

```tsx
import '../css/app.css';
import { createInertiaApp } from '@inertiajs/react';
import { adminLayout, resolveAdminPage } from '@laravel-admin/react/layout';

void createInertiaApp({
    layout: adminLayout,
    resolve: (name) => resolveAdminPage(name, import.meta.glob('./pages/**/*.tsx')),
});
```

`adminLayout` wraps every page whose component name starts with `admin/` (except `admin/auth/`) in the admin shell. `resolveAdminPage` looks a component up in your `./pages` first and in the package's own pages second, so you can replace any built-in page by creating a file with the same name.

In `resources/views/app.html`, load the entry point alone, since the panel's page components are not files under `resources/js/pages`, and add the dark-mode script to the `<head>` to avoid a flash before hydration (it is the exported `themeScript`):

```html
<script>(function(){try{var t=localStorage.getItem('admin-theme');if(t==='light'||t==='dark')document.documentElement.classList.add(t)}catch(e){}})()</script>

{{ vite_react_refresh() }}
{{ vite("resources/js/app.tsx") }}
```

### Package entry points

| Import | Contains |
| --- | --- |
| `@laravel-admin/react` | Components (`PageHeader`, `DataTable`, `SchemaForm`, `Infolist`, widgets), the registries `fields`, `columns`, `widgets`, `hooks`, theme helpers, and everything from `@laravel-admin/core` |
| `@laravel-admin/react/layout` | `adminLayout`, `resolveAdminPage` |
| `@laravel-admin/react/pages` | The package's own Inertia pages (`pages` glob) |
| `@laravel-admin/react/styles.css` | Theme tokens and the Tailwind `@source` for the package |
| `@laravel-admin/react/ui/*` | The shadcn-style primitives |

## Database tables the panel needs

The panel registers its own migrations, and only when you turn on a feature that needs them.

| Feature | Table |
| --- | --- |
| `database_notifications*` | `admin_notifications` |
| `access_tokens`, `mcp*` | `admin_access_tokens` |
| `activity_log` (and MCP writes) | `admin_activity` |
| `saved_views` | `admin_table_views` |
| a resource with `ImportAction` | `admin_imports` and its related tables |

Run `laravel migrate` after enabling one. The migrations are added to the application's migrator when the provider registers; if the combined set does not validate (for example a duplicate migration name), the panel's migrations are skipped silently.

## Gotchas

- **Actions replace the defaults.** A table with no explicit actions gets view (if `has_view`), edit and delete, plus a bulk delete. As soon as you call `.action(..)`, `.actions(..)`, `.bulk_action(..)` or `.bulk_actions(..)`, that list is yours: re-add `EditAction::make()` and `DeleteAction::make()` yourself (see `AuthorResource` in the playground).
- **Policies are not wired automatically.** `can_view_any`, `can_create`, `can_update` and `can_delete` default to `true`. Call the framework's policy check from them: `request.can(PostPolicy::delete, post).await`. See [Resources](resources.md).
- **The tenant column belongs in the input.** In a panel with tenancy, a resource's `Input` must declare the tenant column (`team_id: Option<i64>`); the panel overwrites it. See [Tenancy](tenancy.md).
- **The frontend packages are not on npm.** They are published from the crate into `resources/js/vendor/laravel-admin/` as TypeScript sources and compiled by your bundler. Do not edit them: `admin:publish` replaces the directory. To change a page, create a file with the same name under `resources/js/pages/admin/`.
- **The commands need the provider.** `laravel admin:install` and the generators are registered by `AdminServiceProvider`, so they do not exist until it is added in `src/app.rs`.

Next: [Resources](resources.md).
