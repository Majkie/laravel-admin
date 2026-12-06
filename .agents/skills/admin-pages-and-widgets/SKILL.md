---
name: admin-pages-and-widgets
description: Builds Laravel Admin custom pages, form pages, resource sub-pages, dashboard widgets, and the React side of the panel: page components under resources/js/pages/admin/, custom field, column and widget components, render hooks, and overriding built-in pages. Use when adding a screen that is not a resource, a settings form, stats or charts, or any React component that renders inside the admin shell.
---

# Admin Pages, Widgets & Frontend

Consult `<admin-docs>/pages.md`, `<admin-docs>/dashboard.md`, and `<admin-docs>/plugins.md` (locate via `.agents/skills/building-admin-panels/scripts/docs-path.sh`). For general Inertia and React conventions, follow the `inertia-frontend` skill.

## Choose the Right Kind of Page

| Need | Use | Register with |
| --- | --- | --- |
| A screen with your own React component (report, overview) | `Page` | `panel.page::<P>()` |
| A form with a save handler (settings) | `FormPage`—no React needed | `panel.form_page::<P>()` |
| An extra screen of a resource, not about one record | `CollectionPage` | `Resource::collection_pages()` |
| An extra tab of one record | `RecordPage` | `Resource::record_pages()` |
| Numbers, charts, or a table on the dashboard or above an index | A widget | `Panel::widget`, `Panel::scoped_widgets`, `Resource::widgets()` |

Prefer a `FormPage` or widgets over a custom React page when they fit: they need no frontend code and come with validation, theming, and translations.

## Custom Pages

Generate both halves with `laravel make:admin-page Reports`, then register `.page::<Reports>()` on the panel:

```rust
// src/admin/reports.rs
use laravel::http::Request;
use laravel_admin::{Page, tenancy};
use serde_json::{Map, Value, json};

pub struct Reports;

impl Page for Reports {
    fn slug() -> String {
        "reports".into()
    }

    fn title() -> String {
        "Reports".into()
    }

    fn navigation_group() -> Option<String> {
        Some("Insights".into())
    }

    async fn can_view(request: &Request) -> laravel::Result<bool> {
        request.can(ReportPolicy::view, ()).await
    }

    async fn props(_request: &Request) -> laravel::Result<Map<String, Value>> {
        let total = tenancy::query::<Post>().count().await?;

        Ok(json!({ "totalPosts": total }).as_object().cloned().unwrap_or_default())
    }
}
```

```tsx
// resources/js/pages/admin/Reports.tsx
import { PageHeader } from '@laravel-admin/react';

interface Props {
    title: string;
    totalPosts: number;
}

export default function Reports({ title, totalPosts }: Props) {
    return (
        <>
            <PageHeader title={title} />
            <p className="text-3xl font-semibold tabular-nums">{totalPosts}</p>
        </>
    );
}
```

- The component name defaults from the slug: `reports` → `admin/Reports`, `settings/billing` → `admin/settings/Billing`. The file must exist at `resources/js/pages/{component}.tsx` or the page fails to resolve. Override with `component()`.
- Components under `admin/` get the admin shell from `adminLayout`. Do not wrap the page in a layout yourself.
- Props are merged next to `admin`, `title`, and `breadcrumbs`. They run on every full page load—put slow data in widgets instead.
- `can_view` defaults to `true`. Override it for anything not meant for every panel user; a denied page loses its navigation item too.
- Resource page slugs cannot be `create`, `actions`, `options`, `filter-options` (collection) or `edit` (record). Any duplicate slug panics at boot.

## Form Pages

A `FormPage` is a `Page` plus `type Input`, `form`, `fill`, and `save`. The built-in `admin/FormPage` component renders it:

```rust
#[laravel::input]
#[validate(anyone)]
pub struct SettingsInput {
    pub site_name: String,
    pub maintenance: Sometimes<bool>,
}

impl FormPage for Settings {
    type Input = SettingsInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("site_name").required().max_length(80))
            .field(Toggle::make("maintenance"))
    }

    async fn fill(_request: &Request) -> laravel::Result<Map<String, Value>> {
        Setting::values().await
    }

    async fn save(_request: &Request, input: SettingsInput) -> laravel::Result<()> {
        Setting::put_many([("site_name", Some(input.site_name))]).await
    }
}
```

Implement `Page` for the same type for its slug, title, navigation, and `can_view`; `can_save` defaults to `can_view`. Build the form as described in the `admin-forms` skill.

## Widgets

```rust
use laravel_admin::{Chart, LazyWidget, Stat, Trend, tenancy};

pub fn revenue_widget() -> LazyWidget {
    LazyWidget::make("revenue", |_request, scope| async move {
        let orders = match scope.period("period") {
            Some(period) => tenancy::query::<Order>().filter(period.condition("created_at")),
            None => tenancy::query::<Order>(),
        };

        Ok(Stat::make("Orders", orders.count().await?).trend(Trend::Up).into())
    })
    .column_span(4)
}
```

- Widgets are `Stat`, `Chart::line|bar|area|pie|doughnut`, `TableWidget`, or `Widget::custom(kind)`; convert each with `.into()`. They sit on a 12-column grid (`column_span`, `column_span_md`, `column_span_sm`).
- **Prefer `LazyWidget` for anything that queries** (`laravel make:admin-widget Revenue`). It loads on its own, fails alone, and takes `visible_when` to skip its query. A batch (`Panel::widgets`, `Panel::scoped_widgets`, `Widgets::new`) is one request that waits for its slowest widget—run its queries together with `laravel::task::try_join!`.
- `LazyWidget` names must be unique on the page.
- Dashboard filters (`Panel::dashboard_filters`) reach widgets through `WidgetScope` (`scope.filter(name)`, `scope.period(name)`). `Panel::widgets` closures get no scope; use `scoped_widgets`.
- Resource widgets: return `Some(Widgets::scoped(|_, scope| ..))` from `Resource::widgets()` and query through `scope.query::<Model>()`, so they follow nested parents and the tenant.
- In a tenant panel always query with `tenancy::query::<M>()` or `scope.query::<M>()`, never `M::query()`.
- Refresh on an interval with `.poll(Duration)`.

## Frontend Conventions

The shell and every built-in page live in the `@laravel-admin/react` package. Your application supplies only what is custom.

- **Build with the package's components** before writing your own: `PageHeader`, `DataTable`, `SchemaForm`, `Infolist`, `Widgets`/`DeferredWidgets`, `Button`, and the primitives under `@laravel-admin/react/ui/*`. Check the package's `src/index.ts` for what is exported.
- **Style with the theme's tokens** (`bg-admin-surface`, `border-admin-border`, `text-admin-text-muted`, and the shadcn-style variables) so pages follow the panel's colors, density, and dark mode. Do not hardcode colors.
- **Use logical properties** (`ms-*`, `ps-*`, `start-*`, `end-*`) instead of left/right so custom components work in right-to-left locales.
- **Read panel state from the shared `admin` prop** (`admin.path`, `admin.id`, the user, the locale). Never hardcode `/admin` in links—build them from `admin.path` or pass URLs from Rust props.
- **Replace a built-in page** by creating a file with the same component name under `resources/js/pages/` (e.g., `resources/js/pages/admin/auth/Login.tsx`). `resolveAdminPage` looks in your pages first.
- **Custom field, column, and widget components** are registered by kind and referenced from Rust:

```tsx
// resources/js/admin.tsx, imported once from resources/js/app.tsx
import { columns, fields, hooks, widgets } from '@laravel-admin/react';

fields.register('color-scale', ColorScaleField); // Field::new("color-scale", "rating")
columns.register('sparkline', SparklineColumn); // Column::new("sparkline", "trend")
widgets.register('revenue', RevenueWidget); // Widget::custom("revenue")
hooks.register('system/EnvironmentBadge', EnvironmentBadge); // panel.render_hook(slots::TOPBAR_END, "system/EnvironmentBadge")
```

  Pass data to them with `.prop(key, value)` on the Rust side. A field component receives `FieldComponentProps` (`field`, `value`, `onChange`, `error`, `disabled`); call `onChange` with the value the `Input` expects.

After frontend changes run `npm run types:check`, `npm run check`, and `npm run build`.
