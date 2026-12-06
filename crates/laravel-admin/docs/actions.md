# Actions

An action is a button on each row, on the selected rows (bulk), or in the table header. It links to a URL or runs async Rust on typed records after an optional confirmation or form.

```rust
use laravel::model::update;
use laravel_admin::{Action, Form, Select};

fn publish() -> Action {
    Action::make("publish")
        .icon("check")
        .color("green")
        .requires_confirmation()
        .modal_description("The post goes live right away.")
        .visible(|post: &Post| post.status == "draft")
        .handle(|mut post: Post, _| async move {
            update!(post { status: "published" }).await?;
            Ok(())
        })
}

table
    .actions([ViewAction::make(), EditAction::make(), publish(), DeleteAction::make()])
    .bulk_actions([DeleteBulkAction::make()])
    .header_actions([publish_all_drafts()])
```

An action's name is the last URL segment of its endpoint (`/admin/posts/actions/publish`) and must be unique per table.

## Placement and handlers

| Placement | Registered with | Handler |
| --- | --- | --- |
| Row | `Table::action`, `Table::actions` | `handle(\|record, data\| ..)` runs once per targeted record, in order. |
| Bulk | `Table::bulk_action`, `Table::bulk_actions` | `handle(..)` for each record, or `handle_all(\|records, data\| ..)` once with a `Vec` of them. |
| Header | `Table::header_action`, `Table::header_actions` | `handle_header(\|data\| ..)`, no record. |

`data` is the validated dialog form as a `serde_json::Map` (empty without a form). The `_with` variants (`handle_with`, `handle_all_with`, `handle_header_with`) pass an `ActionContext` as the last argument.

An action defined as `Action::make("x").handle(..)` is a row action when added with `action(..)` and a bulk action when added with `bulk_action(..)`: the same handler type works for both.

### ActionContext

| Method | Returns |
| --- | --- |
| `request()` | The `&Request` that runs the action: session, headers, `request.can(..)`. |
| `user().await?` | The signed-in `Option<AdminUser>` as `Panel::user` describes them. Loaded once per run. |
| `tenant::<T>()` | `Option<&T>`, the current tenant when `T` is the panel's tenant model. |

```rust
.handle_with(|post: Post, _, cx| async move {
    let user = cx.user().await?.ok_or_else(|| laravel::abort(403))?;
    Notification::make().title("Claimed").body(user.name).success().send()?;
    Ok(())
})
```

## Presentation

| Method | Purpose |
| --- | --- |
| `label(text)` | Defaults to the humanized name. |
| `icon(name)` | One of `pencil`, `trash`, `check`, `eye`, `plus`, `download`, `archive`, `send`, `star`, `refresh`. Others show no icon. |
| `icon_button()`, `labeled()` | Show only the icon in tables (rows and header), with the label as tooltip and accessible name; `labeled()` brings the label back. Ignored without an icon. View pages and forms always show labels. |
| `color(name)` | `gray`, `green`, `yellow`, `red`, `blue`. `red` styles the confirm button as destructive. |
| `destructive()` | Marks the action destructive: it asks for confirmation and MCP offers it only where destructive actions are allowed. Independent of `color`. |
| `requires_confirmation()` | Ask in a dialog first. |
| `modal_heading(text)`, `modal_description(text)`, `confirm_label(text)` | Dialog text; heading and confirm label default to the label. On an action with a `form(..)`, `confirm_label` also sets the text of the form dialog's submit button. |
| `form(Form)` | Collect input in the dialog; validated with the form's rules and passed to the handler as `data`. |
| `fill(\|record: &M\| json!({..}))` | Prefill a row action's form from the record. Without it a field takes the record's attribute of the same name, then the field default. Bulk and header actions use field defaults only. |
| `success_message(text)` | The toast after the action ran. |
| `success_notification(Notification)` | A richer notification instead. |
| `url(url)`, `record_url(\|key\| ..)` | Make the action a link (header / row). |

A handler may send its own `Notification::send()`, which replaces the default toast. Without one, the toast says what ran and, for a bulk action that skipped records, how many ("Posts published. 2 of 5 skipped.").

## Modals and forms

```rust
Action::make("assign_author")
    .modal_heading("Assign author")
    .confirm_label("Assign")
    .success_message("Author assigned.")
    .form(Form::make().field(Select::make("author_id").required().relationship::<Author>("name")))
    .handle(|mut post: Post, data| async move {
        let author_id = data["author_id"].as_i64();
        update!(post { author_id }).await?;
        Ok(())
    })
```

The dialog's form is a full `Form`: relationship selects search the server at `{actions}/{name}/options/{field}`, and live fields, conditions and dependent selects work (`.../actions/{name}/form-state`). Invalid `data` fails as a validation error on the form's fields.

## Visibility and authorization

| Method | Effect |
| --- | --- |
| `visible(\|m: &M\| bool)`, `hidden(\|m: &M\| bool)` | Per record. A hidden action is also refused on the server. |
| `authorize(\|request, m: &M\| Box::pin(async { Ok(true) }))` | Per record, with the request for the user and policies. Left out of unauthorized rows and refused on the server. May be added more than once; all must pass. |
| `authorize_request(\|request\| Box::pin(async { Ok(true) }))` | For the whole action, every placement. Use it for header actions. |

```rust
Action::make("archive")
    .authorize(|request, post: &Post| Box::pin(request.can(PostPolicy::archive, post)))
    .handle(|post: Post, _| post.archive())
```

Rules:

- A bulk action runs on the selected records it is visible and authorized for and skips the others; the toast reports how many. It answers 403 when none qualify, and 404 when no key exists.
- A row action on a record it is not allowed for is a 403; a malformed key is a 404.
- At most 500 keys per request. "Select all N matching" sends `{ "matching": { "search", "filters" } }` instead; rows are read in batches of 200 by key, the handler runs once per batch (so `handle_all` sees at most 200 records), and each batch is authorized like selected keys.
- Only the table's own rows can be targeted: its scopes (and the tenant) apply.
- `authorize` runs for each listed row (a few at a time) and each selected record, so keep it to the policy's own work.

## Built-in actions

| Action | Does |
| --- | --- |
| `ViewAction::make()` | Link to the view page; authorized by `can_view`. Left out of the table when the resource has no view page (`has_view`). |
| `EditAction::make()` | Link to the edit page; authorized by `can_update`; hidden on trashed rows. |
| `DeleteAction::make()` | Delete after confirmation; authorized by `can_delete`. |
| `DeleteBulkAction::make()` | Bulk delete; also needs `can_delete_any`. |
| `ExportAction::make()`, `ExportBulkAction::make()` | See [Export](#export). |
| `ImportAction::make()` | See [Import](#import). |

`ViewAction`, `EditAction` and `DeleteAction` are icon buttons in table rows; call `.labeled()` to show their text, e.g. `EditAction::make().labeled()`.

The built-ins are wired to the resource's `can_*` hooks and delete the uploaded files of a deleted record (unless the field says `keep_removed_files()`).

## Soft deletes

A model with a nullable `deleted_at` column is soft-deleted: `DeleteAction`, `DeleteBulkAction` and MCP `delete_record` set the timestamp. Add these to bring trash into the UI (as `AuthorResource` does):

```rust
table
    .filter(TrashedFilter::make())
    .action(RestoreAction::make())
    .action(ForceDeleteAction::make())
    .bulk_action(RestoreBulkAction::make())
    .bulk_action(ForceDeleteBulkAction::make())
```

Trashed rows are hidden unless `TrashedFilter` asks for "With trashed" or "Only trashed". Restore and force-delete are visible only on trashed rows, and delete and edit only on live rows. Their policies are `can_restore`, `can_restore_any`, `can_force_delete`, `can_force_delete_any`. `ForceDeleteAction` is the one that really removes the row and its uploaded files.

## Export

```rust
table
    .header_action(ExportAction::make())
    .bulk_action(ExportBulkAction::make())
```

The dialog lets the user pick a format and the columns; header exports follow the table's current search, filters and view, bulk exports the selected keys.

| `ExportAction` method | Default |
| --- | --- |
| `label(text)` | "Export" ("Export selected" for the bulk one) |
| `formats([ExportFormat::Csv, ExportFormat::Xlsx])` | both; with one format the dialog hides the selector |
| `queue_above(rows)` | 1000 |
| `file_name(name)` | `{plural}-{date}` |
| `expires_after(Duration)` | 24 hours |
| `chunk_size(rows)` | 500 |

Below the threshold the file is generated in the request and the download starts. Above it, an `ExportJob` is queued and the user gets a notification with a signed download link when it is ready. Queuing needs `database_notifications()` on the panel and a user with an id; without them the export always runs in the request. Run `laravel queue:work` for queued exports. Files go to the `local` disk under `admin-downloads`.

Per column: `exportable(false)` leaves it out, `export_using(|value| ..)` formats the value.

## Import

```rust
ImportAction::make()
    .columns([
        ImportColumn::make("name").required().example("Ann Author"),
        ImportColumn::make("email").required().example("ann@example.com"),
    ])
    .update_by("email")
```

The dialog is a three-step wizard: upload a CSV or XLSX file, map its headers to the columns, review. The rows are then imported by a queued `ImportJob` in chunks. The result arrives as a notification ("N created, M updated, K failed") with a "Download failed rows" link when some failed.

| Method | Purpose |
| --- | --- |
| `ImportAction::label`, `columns`, `update_by`, `chunk_size`, `max_rows` | `columns` defaults to the form's fields; `chunk_size` 200; `max_rows` 50,000. `update_by(column)` updates the row with the same value instead of creating a duplicate. |
| `ImportColumn::make(name)` | `label`, `required()`, `optional()`, `example(text)`, `guess([headers])` (extra header names to match automatically). |

Rows go through the resource's form and input like a create or update, so rules, conditions and tenancy apply. These field kinds are skipped: uploads, `MultiSelect`, `CheckboxList`, `Repeater`, `KeyValue`, `TagsInput`, `ToggleButtons`, `Placeholder`. Select and radio cells match an option's value or label. Importing registers the `admin_imports` migrations and needs a queue worker and the database notifications for the result.

## Gotchas

- Calling `.action(..)` replaces the resource's default row actions; re-add `EditAction::make()` and `DeleteAction::make()` (see [Getting started](getting-started.md#gotchas)).
- A bulk action works on the targets' *current* visibility: records the user selected before another request changed their state are skipped, not failed.
- `authorize` and `authorize_request` take a boxed future (`Box::pin(..)`), unlike form closures, which take plain `async` blocks.
- `ExportBulkAction::make()` returns an `ExportAction`, the others return `Action`.
- Header actions of a nested relation table are dropped: they would act on the whole resource.
- Actions are destructive over MCP only when flagged with `destructive()`; the colour is cosmetic. See [MCP](mcp.md).
