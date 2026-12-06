# Performance

The panel is built so the number of queries per page does not grow with the number of rows. The playground's tests pin these counts (`tests/query_counts.rs`, `table_query_counts.rs`, `view_query_counts.rs`, `form_page_query_counts.rs`, `global_search_query_counts.rs`, `mcp_query_counts.rs`, `widget_queries.rs`), each in its own test binary because the query listener is process-wide.

## What a request costs

| Page | Queries |
| --- | --- |
| Resource index (playground posts) | The page, the total (`COUNT`), one query per relationship, count or many-to-many column of the page (not per row), one footer aggregate when a column summarizes, and one query per navigation badge. Filter options are not loaded for relationship filters that search on the server. |
| Index, partial reloads (sort, page, search) | The same minus the navigation and badges: the shared `admin` prop is lazy and skipped. |
| Index, deferred widgets | Only the widgets' own queries. |
| Dashboard | A count per resource card, the navigation badges, and the widgets in a deferred request (see below). |
| Edit page | The record, one query per relationship field to label its selected value, and for a many-to-many field one for the join table and one for the labels. |
| View page | The record plus one query per relation named in `view_query`. |
| Form page | One statement to load, one to save. |
| Global search | One query per resource, in parallel, whatever the number of matches. |
| MCP `list_records` | The same queries as the index. |

## Rules of thumb

- **Counts and related labels are batched.** `relationship::<P>(label)`, `counts::<C>(fk)`, `count_related(rel)` and `many_to_many(rel, label)` columns load with one grouped query per page. Sorting by them sorts in SQL.
- **Use cursor pagination for tables that grow without bound.** `cursor_paginate()` never runs a `COUNT`, and deep pages cost the same as the first; give the table an indexed sort column. See [Tables](tables.md#pagination).
- **Search the database's index, not `LIKE '%x%'`.** `full_text_search(..)` replaces a scan with the FTS5, GIN or FULLTEXT index. Only SQLite is covered by this crate's tests.
- **Keep per-row closures free of queries.** `can_delete`, `Action::authorize`, `disabled_when` and `visible` run for each listed row. Eager-load what they need in the table, or compare the model's own fields.
- **Keep `navigation_badge` to one cheap query**: it runs on every full page load of every admin page for each visible item.
- **Eager-load for the view page** with `view_query` (`query.with((Post::author, Post::tags))`). Entries that read a relation you did not load show nothing rather than running a query per record.
- **Use `preload()` only for small tables.** Relationship selects load only the selected label with the page and search the rest on demand, 25 rows at a time.

## Lazy loading

### Fields

The select, multi-select, date and date-time, file and image upload, color picker, rich editor and Markdown editor components are code-split: their JavaScript (and the editor's, tiptap) downloads only when a form that has such a field renders. The same holds for the chart widget. A form of text inputs ships none of it.

### Widgets

Dashboard and resource widgets are Inertia deferred props. The page renders first with a placeholder of the widget's size; the client fetches the widgets right after.

- A batch (`Panel::widgets`, `Widgets::new`) is one request: it takes as long as its slowest widget, so run its queries concurrently with `laravel::task::try_join!`.
- A `LazyWidget` is its own deferred prop, so it loads independently, can fail alone, and never holds up the others. Prefer it for anything slow, and give it `visible_when` to skip the query entirely for users who cannot see it.
- A table widget's paging, sorting and search reload only that widget.
- `poll(Duration)` reloads widgets on an interval, only while the tab is visible.

### Navigation and shared props

The `admin` shared prop (navigation, badges, user) is lazy: sorting or paging a table does not compute it again. The unread notification count is one query per full page load.

## Gotchas

- The dashboard runs a count per resource card on every full load. A panel with many resources pays for each one; badges add to that.
- `Table::view`, `groupable` and summaries each narrow or add queries to every page; the footer is one extra aggregate.
- Saved views add one query per table load (the user's views), except for tables that have nothing to save (no search, sorting, filters, grouping or toggleable columns) and tables that call `table.saved_views(false)`.
- An `ExportAction` generates in the request below `queue_above` rows (default 1000): lower it or set up the queue and database notifications for big tables.
- Query-count tests must live in a binary of their own: the framework's `db::listen` sees every query of the process.
