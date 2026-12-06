# Resources

A resource is a type that implements `Resource`: it binds a model to a form, a table and an input, and decides who may do what.

```rust
use laravel::http::Request;
use laravel_admin::{Form, Resource, Table, TextColumn, TextInput};

use crate::models::{Post, PostPolicy};

pub struct PostResource;

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct PostInput {
    pub title: String,
    pub body: Option<String>,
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

    async fn can_delete(request: &Request, post: &Post) -> laravel::Result<bool> {
        request.can(PostPolicy::delete, post).await
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title").sortable().searchable())
    }
}
```

Register it with `panel.resource::<PostResource>()`. Resources are listed in the navigation in registration order.

## Required items

| Item | Purpose |
| --- | --- |
| `type Model` | The model; it must be `Serialize`. |
| `type Input` | The typed request body that fills the model on create and update. |
| `fn form(Form) -> Form` | See [Forms](forms.md). |
| `fn table(Table) -> Table` | See [Tables](tables.md). |

## Identity

| Hook | Default |
| --- | --- |
| `slug() -> String` | The model's table name; the URL segment after the panel path. |
| `label()` | The humanized model name ("Blog post"). |
| `plural_label()` | The humanized table name ("Blog posts"). |
| `record_title(&Model) -> String` | The record's `title`, `name`, `label` or `email` attribute, else "Post #3"; used in breadcrumbs and page titles. |
| `per_page() -> u64` | `15`. A `Table::per_page` set in `table()` wins. |

Two resources over the same model need different `slug()`s; the panel panics at boot when two entries share a slug.

## Navigation

| Hook | Default | Notes |
| --- | --- | --- |
| `navigation_label()` | `plural_label()` | |
| `navigation_group()` | none | Items without a group are listed first. Order groups with `Panel::navigation_groups`. |
| `navigation_icon()` | none | A name from the frontend icon registry (`file`, `users`, `tags`, `chart`, `settings`, `key`, `clock`, ...). |
| `navigation_sort()` | `0` | Lower first, then registration order. |
| `navigation_parent()` | none | The slug of another resource or page; the item becomes its child and the parent's own page becomes the first child, "Overview". One level only. |
| `navigation_badge(&Request)` | none | Text next to the item. |
| `show_in_navigation(&Request)` | `true` | Hides the item; the pages stay reachable. Use `can_view_any` to deny them. |

`navigation_badge` runs on every full page load for every visible item (not on partial reloads such as sorting or paging), so keep it to one cheap query:

```rust
async fn navigation_badge(_request: &Request) -> laravel::Result<Option<String>> {
    let drafts = tenancy::query::<Post>().filter(Post::status.eq("draft")).count().await?;
    Ok((drafts > 0).then(|| drafts.to_string()))
}
```

Add plain links with `Panel::navigation_item(NavigationItem::make("Docs", "https://example.com").icon("file").group("Help").sort(5).badge("new"))`.

## Authorization hooks

All hooks are `async fn (request: &Request[, model: &Model]) -> laravel::Result<bool>` and default to `true`, except where noted. A denied request gets a 403; the matching button disappears.

| Hook | Guards |
| --- | --- |
| `can_view_any(request)` | The navigation item, the index page, the actions endpoint. |
| `can_view(request, model)` | The view page, custom record pages and nested resources of the record. |
| `can_create(request)` | The create page and store; the create button. |
| `can_update(request, model)` | The edit page and update; the edit link and `EditAction`; inline-edit columns; reordering; relation tables on the edit page. |
| `can_delete(request, model)` | The delete route, `DeleteAction`, `DeleteBulkAction`. Runs once per listed row: keep it free of queries. |
| `can_delete_any(request)` | Whether the bulk delete button shows at all. |
| `can_restore(request, model)` | Defaults to `can_delete`. |
| `can_restore_any(request)` | `true`. |
| `can_force_delete(request, model)` | Defaults to `can_delete`. |
| `can_force_delete_any(request)` | `true`. |

The checks are plain Rust. To use the framework's policies call `request.can(PolicyType::method, &model).await?`. Nothing resolves a policy for you.

## View page and infolist

Return `true` from `has_view()` to get a read-only page at `{slug}/{key}` and a `ViewAction` in the table. Without `infolist()` the page derives entries from the form's fields. See [Infolists](infolists.md).

| Hook | Purpose |
| --- | --- |
| `has_view() -> bool` | Enables the page; when enabled, a row links to the view page instead of the edit page. A `ViewAction` in the table of a resource without it is left out, so no row links to a missing page. |
| `infolist(Infolist) -> Infolist` | The entries of the page. |
| `view_query(Builder<Model>) -> Builder<Model>` | Eager-load relations the entries read, such as `query.with((Post::author, Post::tags))`. |

## Extra pages, widgets and relations

| Hook | Purpose |
| --- | --- |
| `collection_pages() -> Vec<CollectionPage<Self>>` | Custom pages that are not about one record, such as `/admin/posts/import`. |
| `record_pages() -> Vec<RecordPage<Self>>` | Custom pages about one record, shown as tabs next to Edit and View. |
| `widgets() -> Option<Widgets>` | Widgets above the index table. See [Dashboard and widgets](dashboard.md). |
| `relations() -> Vec<Relation>` | Related tables on the edit page. See [Relations](relations.md). |
| `global_search(GlobalSearch<Model>)` | See [Global search](global-search.md). |
| `mcp(Mcp) -> Mcp` | See [MCP](mcp.md). |

Pages are described in [Pages](pages.md). Their slugs may not be `create`, `actions`, `options` or `filter-options` (collection pages) or `edit` (record pages).

## Tenancy hooks

| Hook | Default |
| --- | --- |
| `without_tenant_scope() -> bool` | `false`. Return `true` for data every tenant shares. |
| `tenant_column() -> Option<String>` | none: the column named after the tenant model (`team_id`). |
| `tenant_ownership() -> Ownership` | Derived from the two above. Override for rows owned through a parent. |

See [Tenancy](tenancy.md).

## Soft deletes

A model with a `deleted_at` column is soft-deleted: `DeleteAction` and the delete route set it instead of removing the row, and the edit page of a trashed record shows a banner and refuses updates. Opt in to the UI with `TrashedFilter`, `RestoreAction`, `ForceDeleteAction` and their bulk variants. See [Actions](actions.md#soft-deletes).

## Stale saves

The edit page carries a `version` prop: a short token of the record's fields and many-to-many values. Send it back as `_version` in the update body; when the record changed since, nothing is saved and `errors._version` is set ("This record was changed by someone else after you opened it."), and the edit page reloads with fresh `values` and `version`. Without `_version` the save behaves as before. `_version` never reaches validation, `Resource::Input` or the activity log.

## Gotchas

- **Defaults are permissive.** A resource with no `can_*` overrides is fully open to whoever may reach the panel.
- **Use the tenant-aware query in your own hooks.** In a panel with tenancy, build queries with `laravel_admin::tenancy::query::<M>()` rather than `M::query()`, or you read other tenants' rows.
- **`navigation_parent` takes a slug, not a type.** An unknown slug or a parent that is itself nested lists the item in its group instead.
- **Slug collisions with nested resources.** A custom page named like a nested resource's path panics at boot with "two routes for ...".
