# Pages

A page is a screen in the panel that is not a resource: a report, a settings form, a system overview. There are three kinds.

| Kind | Use | Register with |
| --- | --- | --- |
| `Page` | Any screen rendered by your own React component. | `panel.page::<P>()` |
| `FormPage` | A page that is a form with a save handler, rendered by the built-in `admin/FormPage`. | `panel.form_page::<P>()` |
| `CollectionPage`, `RecordPage` | An extra screen of a resource. | `Resource::collection_pages`, `Resource::record_pages` |

## Custom page

```rust
use laravel::http::Request;
use laravel_admin::Page;
use serde_json::{Map, Value, json};

pub struct Reports;

impl Page for Reports {
    fn slug() -> String {
        "reports".into()
    }

    fn title() -> String {
        "Reports".into()
    }

    fn component() -> String {
        "admin/Reports".into()
    }

    fn navigation_group() -> Option<String> {
        Some("Insights".into())
    }

    fn navigation_icon() -> Option<String> {
        Some("chart".into())
    }

    async fn props(_request: &Request) -> laravel::Result<Map<String, Value>> {
        let total = laravel::model::__query::<Post>().count().await?;
        Ok(json!({ "totalPosts": total }).as_object().cloned().unwrap_or_default())
    }
}
```

```tsx
import type { AdminShared } from '@laravel-admin/react';
import { PageHeader } from '@laravel-admin/react';

interface Props {
    admin: AdminShared;
    title: string;
    totalPosts: number;
}

export default function Reports({ title, totalPosts }: Props) {
    return (
        <>
            <PageHeader title={title} />
            <p>{totalPosts}</p>
        </>
    );
}
```

Put the component at `resources/js/pages/admin/Reports.tsx`. Pages under `admin/` get the shell through `adminLayout`. `laravel make:admin-page Reports` writes both files.

| `Page` item | Default |
| --- | --- |
| `slug()` | required; may have several segments (`settings/billing`) |
| `title()` | required |
| `component()` | the component named after the slug (`reports` is `admin/Reports`, `settings/billing` is `admin/settings/Billing`); `admin/FormPage` for a `FormPage`. Return a name to override. |
| `navigation_label()` | the title |
| `navigation_group()`, `navigation_icon()`, `navigation_sort()`, `navigation_parent()`, `navigation_badge(&Request)`, `show_in_navigation(&Request)` | as for [resources](resources.md#navigation) |
| `can_view(&Request)` | `true`; a denied request gets a 403 and no navigation item |
| `props(&Request)` | none; merged next to `admin`, `title` and `breadcrumbs` |

A sub-page lists under its parent with `navigation_parent() -> Some("reports".into())`; breadcrumbs follow it. A slug already used by a resource or page panics at boot.

## Form page

```rust
pub struct Settings;

impl Page for Settings {
    fn slug() -> String {
        "settings/general".into()
    }

    fn title() -> String {
        "General".into()
    }
}

#[laravel::input]
#[validate(anyone)]
pub struct SettingsInput {
    pub site_name: String,
    pub maintenance: bool,
    pub maintenance_message: Option<String>,
}

impl FormPage for Settings {
    type Input = SettingsInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("site_name").required().max_length(80))
            .field(Toggle::make("maintenance"))
            .field(
                Textarea::make("maintenance_message")
                    .visible_when(field("maintenance").is_true())
                    .required_when(field("maintenance").is_true()),
            )
    }

    async fn fill(_request: &Request) -> laravel::Result<Map<String, Value>> {
        Setting::values().await
    }

    async fn save(_request: &Request, input: SettingsInput) -> laravel::Result<()> {
        Setting::put_many([("site_name", Some(input.site_name))]).await
    }
}
```

A `FormPage` is also a `Page` (the navigation, slug and `can_view` come from there). The panel serves the form, its live updates and relationship options, validation, header actions and the save.

| `FormPage` item | Default |
| --- | --- |
| `type Input` | the typed, validated request body |
| `form(Form) -> Form` | required |
| `save(&Request, Input)` | required |
| `fill(&Request)` | the initial values as a map; empty |
| `description()` | none |
| `submit_label()` | "Save changes" |
| `saved_message()` | "Saved." |
| `header_actions() -> Vec<Action>` | none; use `handle_header` actions |
| `can_save(&Request)` | `can_view` |

## Resource pages

```rust
fn collection_pages() -> Vec<CollectionPage<Self>> {
    vec![CollectionPage::make("import", "admin/posts/Import")
        .label("Import")
        .props(|_| async { Ok(json!({ "statuses": STATUSES }).as_object().cloned().unwrap_or_default()) })]
}

fn record_pages() -> Vec<RecordPage<Self>> {
    vec![RecordPage::make("analytics", "admin/posts/Analytics")
        .label("Analytics")
        .icon("chart")
        .props(|_, post: Post| async move {
            Ok(json!({ "words": post.body.as_deref().map_or(0, |b| b.split_whitespace().count()) })
                .as_object()
                .cloned()
                .unwrap_or_default())
        })]
}
```

`CollectionPage::make(slug, component)` is `/admin/{resource}/{slug}`, needs `can_view_any`, and renders with `title`, `resource`, `breadcrumbs` and `admin` plus its props. `RecordPage::make(slug, component)` is `/admin/{resource}/{key}/{slug}`, needs `can_view` for the record (404 when missing), renders with `record` (`{ key, title }`) and `subNavigation`, and shows as a tab next to Edit and View. Both have `label(text)` (default: the humanized slug) and `props(closure)`; `RecordPage` also has `icon(name)`.

## Gotchas

- A plain `Page` without `component()` renders the component named after its slug; create `resources/js/pages/admin/{Name}.tsx` for it or the page fails to resolve.
- Resource page slugs cannot be `create`, `actions`, `options` or `filter-options` (collection) or `edit` (record); the panel panics when it is built.
- A page's props run on every full page load; use `Widgets`/`LazyWidget` for slow data (see [Performance](performance.md)).
