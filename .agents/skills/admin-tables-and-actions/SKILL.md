---
name: admin-tables-and-actions
description: Builds Laravel Admin tables and actions: columns, inline-edit columns, filters, search, sorting, pagination, grouping, summaries, views, row, bulk and header actions with confirmation or form dialogs, export, import, and soft deletes. Use when writing or changing a Resource's table(), adding a button that acts on records, or working with laravel_admin::Table or Action.
---

# Admin Tables & Actions

Consult `<admin-docs>/tables.md` and `<admin-docs>/actions.md` (locate via `.agents/skills/building-admin-panels/scripts/docs-path.sh`) for the full column, filter, and action catalogs.

## Tables

```rust
use laravel::db::{Direction, col};
use laravel_admin::{
    BadgeColumn, DateColumn, DateRangeFilter, SelectFilter, Table, TextColumn, ToggleColumn, TrashedFilter,
};

fn table(table: Table) -> Table {
    table
        .column(TextColumn::make("title").sortable().searchable().limit(40))
        .column(TextColumn::make("author_id").label("Author").relationship::<Author>("name").sortable())
        .column(TextColumn::make("comments_count").label("Comments").counts::<Comment>("post_id").sortable())
        .column(BadgeColumn::make("status").colors([("draft", "gray"), ("published", "green")]))
        .column(ToggleColumn::make("featured"))
        .column(TextColumn::make("price").money("USD").align_end())
        .column(DateColumn::make("created_at").label("Created").since().sortable().toggleable())
        .filter(SelectFilter::make("status").options([("draft", "Draft"), ("published", "Published")]))
        .filter(SelectFilter::make("author_id").relationship::<Author>("name"))
        .filter(DateRangeFilter::make("created_at").label("Created"))
        .view("Drafts", |q| q.filter(col("status").eq("draft")))
        .default_sort("created_at", Direction::Desc)
}
```

- Columns opt in to behavior: add `sortable()` and `searchable()` deliberately. Make the title-like column searchable and sort by indexed columns.
- Chain mixed column and filter types with `.column(..)`/`.filter(..)`; `.columns([..])`/`.filters([..])` replace everything and need one type.
- Show related data with the batched helpers, never by loading relations yourself: `relationship::<Parent>(label)` on a foreign-key column, `counts::<Child>(foreign_key)`, `count_related(Model::relation)`, and `many_to_many(Model::relation, label)` (on `BadgesColumn`). Each costs one query per page, not per row, and sorts in SQL.
- Badge colors are `gray`, `green`, `yellow`, `red`, `blue`; they follow the panel's theme roles.
- Inline-edit columns (`ToggleColumn`, `CheckboxColumn`, `SelectColumn`, `TextInputColumn`) save through the resource's `can_update`. Give them `rule(..)`/`required()` like a form field.
- Closures over a record need the model type on the parameter: `.disabled_when(|post: &Post| post.status != "published")`. They run for each listed row—no queries inside.
- Unknown sorts, filters, and option values in the query string are ignored, so tables are safe to link to with `?filters[status]=draft&sort=-title`.

### Scaling Up

- A table that grows without bound: `cursor_paginate()` (no `COUNT`, constant-cost deep pages) with an indexed sort column.
- Searching long text: `full_text_search(FullTextSearch::columns([..]))` over an index you create in a migration, instead of `LIKE '%term%'`. `search_using(|term| ..)` customizes the condition.
- Footer totals: `summarize(Summarize::Sum)` on a column. Grouping: `groupable([..])` and `group_by(..)`. Drag ordering: `reorderable("sort_order")`.
- Preset tabs: `view(label, |q| ..)`. User-saved views: `Panel::saved_views()` (needs `laravel migrate`).
- Users building their own AND/OR filters: `QueryBuilder::make("query").text("title").date("published_at")...`.

## Actions

An action is a button on each row, on the selected rows, or in the table header. One definition works as a row and a bulk action:

```rust
use laravel::model::update;
use laravel_admin::{Action, DeleteAction, DeleteBulkAction, EditAction, ExportAction, Form, Select};

fn publish() -> Action {
    Action::make("publish")
        .icon("check")
        .color("green")
        .requires_confirmation()
        .modal_description("The post goes live right away.")
        .visible(|post: &Post| post.status == "draft")
        .authorize(|request, post: &Post| Box::pin(request.can(PostPolicy::publish, post)))
        .success_message("Post published.")
        .handle(|mut post: Post, _| async move {
            update!(post { status: "published" }).await?;
            Ok(())
        })
}

fn assign_author() -> Action {
    Action::make("assign_author")
        .form(Form::make().field(Select::make("author_id").required().relationship::<Author>("name")))
        .handle(|mut post: Post, data| async move {
            let author_id = data["author_id"].as_i64();
            update!(post { author_id }).await?;
            Ok(())
        })
}

table
    .actions([EditAction::make(), publish(), assign_author(), DeleteAction::make()])
    .bulk_actions([publish(), DeleteBulkAction::make()])
    .header_action(ExportAction::make())
```

### Rules That Matter

- **Your first action replaces the defaults.** A table with no actions gets view (with `has_view`), edit, delete, and bulk delete. Calling `.action(..)`, `.actions(..)`, `.bulk_action(..)`, or `.bulk_actions(..)` makes the list yours—re-add `EditAction::make()`, `DeleteAction::make()`, and `DeleteBulkAction::make()`.
- **Pick the handler by placement.** `handle(|record, data| ..)` runs once per record (row and bulk); `handle_all(|records, data| ..)` once per batch of up to 200 for bulk; `handle_header(|data| ..)` for header actions with no record. The `_with` variants add an `ActionContext` (`cx.request()`, `cx.user().await?`, `cx.tenant::<Team>()`).
- **Authorize every action that changes data.** `visible`/`hidden` and `authorize` are enforced on the server too. `authorize` and `authorize_request` take a boxed future (`Box::pin(..)`); use `authorize_request` for header actions. They run per listed row—keep them to the policy's own work.
- **Name actions as verbs in snake_case, unique per table** (`publish`, `assign_author`). The name is the URL segment: `POST /admin/posts/actions/publish`.
- **Write small action functions** returning `Action` next to the resource, as above, rather than inlining long builders in `table()`. Push multi-step domain work into `src/actions/` and call it from the handler.
- **Flag dangerous actions with `destructive()`.** It asks for confirmation and gates the action over MCP; `color("red")` is only cosmetic.
- `data` is the validated dialog form as a `serde_json::Map`. The dialog form is a full `Form` (relationship selects, conditions, live fields).
- Icons are limited to `pencil`, `trash`, `check`, `eye`, `plus`, `download`, `archive`, `send`, `star`, `refresh`; others show nothing.
- Send a custom toast from the handler with `Notification::make()...send()?`; it replaces the default one.
- Bulk actions skip records they are not visible or authorized for and report how many; they answer 403 only when none qualify.

### Soft Deletes

A model with a nullable `deleted_at` column is soft-deleted by `DeleteAction` automatically. The trash UI is opt-in:

```rust
table
    .filter(TrashedFilter::make())
    .action(RestoreAction::make())
    .action(ForceDeleteAction::make())
    .bulk_action(RestoreBulkAction::make())
    .bulk_action(ForceDeleteBulkAction::make())
```

### Export & Import

- `ExportAction::make()` as a header action and `ExportBulkAction::make()` as a bulk action export the table's columns as CSV or XLSX. Leave a column out with `exportable(false)`; format it with `export_using(..)`. Above `queue_above` rows (default 1000) the export is queued and needs `database_notifications()`, a panel user with an id, and a queue worker.
- `ImportAction::make().columns([ImportColumn::make("email").required()]).update_by("email")` imports CSV/XLSX rows through the resource's form and input in a queued job. It needs `laravel migrate`, a queue worker, and database notifications for the result.
