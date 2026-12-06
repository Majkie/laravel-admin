# Tables

`Resource::table` returns a `Table`. The panel loads one page of rows for the request, applying search, filters, sorting, grouping and the active view on the server.

```rust
use laravel::db::{Direction, col};
use laravel_admin::{
    BadgeColumn, DateColumn, DateRangeFilter, SelectFilter, Summarize, Table, TextColumn, ToggleColumn,
};

fn table(table: Table) -> Table {
    table
        .column(TextColumn::make("title").sortable().searchable().limit(40))
        .column(BadgeColumn::make("status").colors([("draft", "gray"), ("published", "green")]))
        .column(ToggleColumn::make("featured"))
        .column(DateColumn::make("created_at").label("Created").since().sortable().toggleable())
        .column(TextColumn::make("sort_order").summarize(Summarize::Max))
        .filter(SelectFilter::make("status").options([("draft", "Draft"), ("published", "Published")]))
        .filter(DateRangeFilter::make("created_at").label("Created"))
        .view("Drafts", |q| q.filter(col("status").eq("draft")))
        .default_sort("created_at", Direction::Desc)
        .per_page(25)
}
```

The request reads `?search=foo&sort=-title&filters[status]=draft&page=2&group=status&view=drafts`. A table with `name("posts")` prefixes every parameter (`posts_search`, `posts_sort`, ...) so several tables can share a page. Unknown sorts, unknown filters and filter values outside a select's options are ignored.

## Table methods

| Method | Purpose |
| --- | --- |
| `column(c)`, `columns([..])` | Append one / replace all (same type; use `column` to mix). |
| `filter(f)`, `filters([..])` | Same for filters. |
| `action(a)`, `actions([..])`, `bulk_action(a)`, `bulk_actions([..])`, `header_action(a)`, `header_actions([..])` | See [Actions](actions.md). |
| `default_sort(column, Direction)` | Used when the request has no valid `sort`; otherwise newest key first. |
| `per_page(n)` | Default 15, or `Resource::per_page`. |
| `cursor_paginate()` | See [Pagination](#pagination). |
| `full_text_search(FullTextSearch)`, `search_using(f)`, `search_using_async(f)` | See [Search](#search). |
| `group_by(column)`, `groupable([..])` | See [Grouping](#grouping). |
| `reorderable(column)` | See [Reordering](#reordering). |
| `view(label, f)` | Preset tab. See [Views](#views). |
| `scope(Condition)`, `where_eq(column, value)` | Constrain the rows on top of search and filters. `where_eq` on an unknown column matches no rows. |
| `name(prefix)` | Prefix the query parameters. |
| `record_url(f)` | Link each row to the URL built from its key. A resource sets it for you. |
| `record_labels(singular, plural)` | Names used in default dialogs and toasts. |

A table also works outside a resource: `table.load::<Model>(&request).await?` returns `TableData`, and `TableWidget::load` puts one on a dashboard.

## Columns

Every column builder has:

| Method | Purpose |
| --- | --- |
| `make(name)`, `label(text)` | Attribute name and heading. |
| `sortable()` | Allows `?sort=name` and `?sort=-name`. |
| `searchable()` | Includes the column in the search. |
| `toggleable()`, `hidden_by_default()` | Lets the user show or hide it from the Columns menu (remembered per table in the browser); `hidden_by_default` also implies `toggleable`. |
| `align_end()` | Right-align, as numbers usually are. |
| `exportable(bool)`, `export_using(\|value\| ..)` | Leave out of exports, or format the exported value. |
| `summarize(Summarize)` | A footer cell. |
| `relationship::<Parent>(label)` | Show `label` of the parent the foreign key points to; searchable and sortable by that label. |
| `counts::<Child>(foreign_key)`, `count_related(Model::relation)` | Show a child count (`has_many`) or a join-table count (many-to-many). One grouped query per page; sorting orders by the count. |

`many_to_many(Model::relation, label)` (on `Column` and `BadgesColumn`) lists the related labels, again with one query per page.

| Column | Shows | Specific methods |
| --- | --- | --- |
| `TextColumn` | text | `money(code)`, `money_cents(code)`, `numeric(decimals)`, `date()`, `date_time()`, `timezone(iana)`, `browser_timezone()`, `since()`, `limit(chars)`, `copyable()`, `wrap()`, `description(text)`, `description_using(\|m: &M\| ..)`, `url(\|m: &M\| ..)`, `url_in_new_tab()` |
| `BadgeColumn` | a colored badge | `colors([(value, color)])` with `gray`, `green`, `yellow`, `red`, `blue` |
| `BadgesColumn` | a list of badges, `+N` for the rest | `many_to_many(rel, label)`, `max_shown(n)` (default 3) |
| `BooleanColumn` | a yes/no mark | none |
| `DateColumn` | a timestamp | `date()`, `date_time()`, `since()`, `timezone(iana)`, `browser_timezone()` |
| `IconColumn` | an icon per value | `icons([(value, icon)])`, `colors([..])`, `boolean()` |
| `ImageColumn` | an image | `circular()`, `size(px)` (default 32), `disk(name)`, `private()`, `fallback(url)` |
| `ColorColumn` | a swatch with its code | `copyable()` |
| `Column::new(kind, name)` | whatever `columns.register(kind, ..)` renders | `prop(key, value)` |

`ImageColumn::disk("public")` reads the cell as a path on that disk, which is what `ImageUpload` saves. `private()` loads it from a signed URL.

## Inline-edit columns

These save as the user edits and revert with a toast when the server refuses. They go through the same actions endpoint (`column:{name}`), so they need no routes of their own.

| Column | Control |
| --- | --- |
| `ToggleColumn` | switch for a bool |
| `CheckboxColumn` | checkbox for a bool |
| `SelectColumn` | dropdown; `options([(value, label)])`, the value must be one of them |
| `TextInputColumn` | text box saved on blur or Enter; `input_type("text" \| "number" \| "email" \| "url" \| "tel")`, `placeholder` |

Shared: `rule(Rule)`, `rules([..])`, `required()` (rejects an empty value), `authorize(\|request, m: &M\| Box::pin(async { Ok(true) }))`, `disabled_when(\|m: &M\| bool)`. The edit needs the resource's `can_update` for the record; `authorize` narrows it. A disabled cell cannot be edited and a request that edits it anyway gets a 403.

```rust
ToggleColumn::make("featured").disabled_when(|post: &Post| post.status != "published")
TextInputColumn::make("name").required().rule(Rule::max_length(255)).sortable().searchable()
```

## Filters

| Filter | Constraint |
| --- | --- |
| `SelectFilter::make(column)` | `WHERE column = value`. `options([(v, l)])` for static choices, `relationship::<P>(label)` for a searched parent, `many_to_many(Model::relation, label)` for rows linked to the chosen related row, `preload()` to ship every option. `label(text)`. |
| `DateRangeFilter::make(column)` | A preset or a `from..to` range, compared by the day in the panel's time zone (see [Time zones](time-zones.md)). `label`, `presets([DatePreset::..])`, `timezone(iana)`, `calendar_dates()` (for a `DATE` column). |
| `QueryBuilder::make(name)` | The user builds nested AND/OR groups of typed constraints. |
| `TrashedFilter::make()` | "With trashed" / "Only trashed" for a model with `deleted_at`. `label`. |

`DatePreset` is `Today`, `Yesterday`, `Last7Days`, `Last30Days`, `ThisMonth`, `LastMonth`, `ThisYear`; presets are resolved against today on the server. In the request they are `filters[created_at]=last_7_days` or `filters[created_at]=2026-01-01..2026-01-31`.

Relationship filters search on the server as the user types when the table has a filter-options URL (a resource sets it); otherwise they load every option.

### Query builder filter

```rust
QueryBuilder::make("query")
    .label("Advanced")
    .text("title")
    .number("id")
    .date("published_at")
    .labeled("Publish on")
    .boolean("featured")
    .select("status", [("draft", "Draft"), ("published", "Published")])
    .many_to_many("tags", Post::tags)
```

Field types: `text` (contains, equals, starts/ends with, is empty), `number`, `date` (compared by day), `boolean`, `select`, `has_many::<Child>(name, foreign_key)` and `many_to_many(name, relation)` ("has any related row"). `labeled(text)` names the last field added. The request carries a JSON tree; every constraint is checked against the fields the filter was built with, and an unknown field, an operator not offered for its type, a value of the wrong type, a tree deeper than four groups or past forty constraints is dropped. Values are always bound parameters.

## Search

`searchable()` columns are searched with `LIKE '%term%'`. Searchable relationship columns search the parent's label. Three ways to change this for the table's own columns:

```rust
table.full_text_search(FullTextSearch::columns(["title", "body"]).fts5("posts_fts"))
table.search_using(|term| col("sku").starts_with(term))
table.search_using_async(|term| async move {
    let ids = Post::search(term).keys().await?;
    Ok(col("id").is_in(ids))
})
```

`FullTextSearch` picks the flavor from the model's connection:

| Database | Uses | Needs |
| --- | --- | --- |
| SQLite | the FTS5 table named with `fts5(table)`, whose `rowid` is the model's key | the table kept in sync by triggers; each word is quoted and given a trailing `*`, so operators in the term are plain text |
| PostgreSQL | `to_tsvector(..) @@ plainto_tsquery(..)` over `columns(..)` (`websearch()` for `websearch_to_tsquery`, `language("english")`) | a GIN index: `table.full_text(columns)` in a migration |
| MySQL, MariaDB | `MATCH (..) AGAINST (..)` natural language mode | a `FULLTEXT` index on exactly those columns |

Only the SQLite flavor is exercised by this crate's tests. The full-text condition replaces `LIKE` on the table's own columns and is `OR`ed with searchable relationship columns.

## Sorting

A column is sortable when it says so. Relationship labels and counts sort by their value. `default_sort(column, direction)` applies when the request has none.

## Pagination

Numbered pages are the default: the page and a `COUNT`. `cursor_paginate()` switches to Previous and Next with no totals and no count query:

```rust
table.cursor_paginate().column(TextColumn::make("id").sortable())
```

Each page starts after the last row of the one before it (`WHERE sort > ? OR (sort = ? AND id > ?)`), so page 10,000 costs the same as page 1 and rows added meanwhile never shift between pages. The cursor is in `cursor` (`posts_cursor` for a table named `posts`); changing the search, sort or a filter drops it and an invalid cursor reads as the first page. NULLs sort last in both directions. Order is the sort then the key, so an indexed sort column keeps deep pages fast. Sorting by a subquery (relationship label, count) cannot use an index in either mode.

## Grouping

```rust
table.groupable(["status", "author_id"]).group_by("status")
```

`groupable` lists the columns the user can choose from the Group by menu; `group_by` sets the default. Each group of the page carries its total row count and, when columns summarize, its own summary row.

## Summaries

`Summarize` is `Sum`, `Average`, `Min`, `Max`, `Count`. A footer shows the value for the rows of the page and for every matching row (and per group when grouped). The footer costs one aggregate query for the page and the matching rows.

## Reordering

```rust
table.reorderable("sort_order")
```

The user drags rows or moves them with the keyboard to reorder by an integer column. The table is ordered by it ascending unless the user sorts by another column; reordering is offered only in that order with no grouping, and needs the resource's `can_update` for every moved row. Give rows distinct values to keep order across pages; rows that share one are renumbered from the smallest.

## Views

`view(label, f)` adds a tab that narrows the table on the server (the total, pages and "select all" follow it). The slug is the label lowercased: `?view=drafts`.

```rust
table.view("Published", |q| q.filter(col("status").eq("published")))
```

Enable `Panel::saved_views()` and every signed-in user can save the current search, sort, filters, grouping and visible columns under a name (at most 40 views of 60 characters per table), pick one as their default, and delete them. A default applies when the table is opened with no parameters of its own. Views are stored in `admin_table_views` per user, panel, tenant and table, so tenants never share them in path, subdomain or custom-domain tenancy. Views saved before the tenant column existed belong to no tenant and no longer show on a tenant's pages; run `laravel migrate` after upgrading. The panel's `user` must return an `AdminUser` with an `id`. A table with no search, sorting, filters, grouping or toggleable columns offers no saved views, and `table.saved_views(false)` turns them off for one table; neither runs the views query.

## Exports

The table's columns drive exports; see [Actions](actions.md#export).

## Wide tables

When a table is wider than its container it scrolls horizontally. The selection checkbox column and the row actions column stay pinned to the edges (mirrored in right-to-left layouts), opaque so scrolled cells never show through, with a shadow while content scrolls under them.

## Gotchas

- Giving a table its first action replaces the resource's default view, edit and delete actions.
- `description_using`, `url`, `disabled_when` and `authorize` need the model type on the closure parameter (`|post: &Post|`).
- A cell's `disabled_when` closure runs for each listed row; keep it free of queries.
