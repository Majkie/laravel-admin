# Infolists

An infolist is the read-only view page of a record. Turn it on with `has_view()`; without `infolist()` the page derives its entries from the form's fields.

```rust
fn has_view() -> bool {
    true
}

fn view_query(query: Builder<Post>) -> Builder<Post> {
    query.with((Post::author, Post::tags))
}

fn infolist(infolist: Infolist) -> Infolist {
    infolist.columns(3).schema([
        Component::from(
            Section::make("Content")
                .column_span(2)
                .columns(2)
                .field(TextEntry::make("title").bold().copyable().column_span_full())
                .field(TextEntry::make("author.name").label("Author").placeholder("No author"))
                .field(TextEntry::make("keywords").badge().column_span_full())
                .field(TextEntry::make("notes").markdown().column_span_full()),
        ),
        Component::from(
            Section::make("Publishing")
                .column_span(1)
                .field(
                    TextEntry::make("status")
                        .options([("draft", "Draft"), ("published", "Published")])
                        .colors([("draft", "gray"), ("published", "green")]),
                )
                .field(BooleanEntry::make("featured").labels("In the spotlight", "Not featured"))
                .field(TextEntry::make("created_at").label("Created").since()),
        ),
    ])
}
```

`Infolist::make()`, `.columns(n)`, `.schema([..])`, `.entry(component)`. Layouts are the form layouts (`Section`, `Grid`, `Fieldset`, `Tabs`). Entries read the serialized record by name. `author.name` reads a relation, which `view_query` must eager-load; `tags.name` over a list reads each item.

Every entry has `make(name)`, `label`, `hint`, `placeholder` (shown for empty values), `column_span`, `column_span_full`, `visible_when(condition)` and `prop(key, value)`.

| Entry | Shows | Specific methods |
| --- | --- | --- |
| `TextEntry` | text | `badge()`, `colors([(value, color)])`, `options([(value, label)])`, `copyable()`, `date()`, `date_time()`, `since()`, `timezone(iana)`, `money(code)`, `money_cents(code)`, `numeric(decimals)`, `url()`, `url_to(url)`, `open_in_new_tab()`, `markdown()`, `html()`, `limit(chars)`, `prefix`, `suffix`, `bulleted()`, `wrap()`, `bold()` |
| `IconEntry` | an icon per value | `icons([(value, icon)])`, `colors([..])`, `boolean()` |
| `BooleanEntry` | a yes/no mark | `labels(on, off)` |
| `ImageEntry` | an image | `disk(name)`, `private()`, `size(px)`, `circular()` |
| `ColorEntry` | a swatch | `copyable()` |
| `KeyValueEntry` | a JSON object as a table | `key_label`, `value_label` |
| `RepeatableEntry` | a list of objects | `schema([..])`, `grid(columns)` |

Both `markdown()` and `html()` values are sanitized on the server before they are sent (`html()` keeps the tags the rich editor can produce; `markdown()` strips all markup from the source text and the browser renders it).

## Gotchas

- A relation path that was not eager-loaded renders as empty rather than loading one query per record.
- A view page needs `can_view` for the record, and links to Edit only when `can_update` allows it.
