# Global search

The command palette (Ctrl+K or Cmd+K) searches every resource the user may see. It calls `GET {path}/-/search?q=term` and shows results grouped by resource.

With no configuration a resource searches its table's `searchable()` columns and its title attribute (`title`, `name`, `label` or `email`), returns five results, newest key first, and each result links to the view page (when `has_view`) or the edit page.

```rust
use laravel_admin::GlobalSearch;

fn global_search(search: GlobalSearch<Post>) -> GlobalSearch<Post> {
    search
        .attributes(["title", "slug"])
        .limit(8)
        .title_using(|post| post.title.clone())
        .details_using(|post| vec![("Status", post.status.clone())])
        .scope_using(|query| query.filter(Post::status.eq("published")))
}
```

| Method | Purpose |
| --- | --- |
| `attributes([..])` | Search exactly these columns with `LIKE`, instead of the table's searchable columns. Columns the model does not have are ignored. |
| `limit(n)` | Results per resource, 1 to 25 (default 5). |
| `title_using(\|m\| String)` | The result's title; defaults to `Resource::record_title`. |
| `details_using(\|m\| Vec<(label, value)>)` | The small lines under the title; defaults to the first two searchable columns that have a value, cut at 80 characters. |
| `scope_using(\|query\| query)` | Narrow the query; put authorisation here when you can, so denied rows are never fetched. |
| `disabled()` | Leave the resource out. |

Search terms are cut at 100 characters. A hit is shown only when the request passes `can_view_any` and `can_view` for the record, and when it can be opened (`has_view`, or `can_update` for the edit page). The query is tenant-scoped in a tenant panel. Resources are searched in parallel, eight at a time, so the cost is one query per resource in the usual case. `can_view` and the openability check run per record after the query; when they drop rows the panel fetches the next batch (after the last key, batches of `3 * limit`, at least 10, at most five batches) until the limit is filled or the matches run out.

A table with `full_text_search` or `search_using` uses that condition for its searchable columns here too (unless `attributes` is set).

## Gotchas

- The default title lookup needs one of `title`, `name`, `label` or `email` on the model; otherwise the result is titled "Post #3" from `record_title`.
- The palette also lists navigation entries; only the records come from this endpoint.
