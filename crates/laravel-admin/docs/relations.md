# Relations

A relation manager shows related records as a table on the parent's edit page. Declare relations on the parent resource.

```rust
impl Resource for AuthorResource {
    type Model = Author;
    type Input = AuthorInput;

    fn relations() -> Vec<Relation> {
        vec![Relation::has_many::<PostResource>("author_id").nested()]
    }
}

impl Resource for TagResource {
    type Model = Tag;
    type Input = TagInput;

    fn relations() -> Vec<Relation> {
        vec![Relation::belongs_to_many::<PostResource, _>(Tag::posts)]
    }
}
```

The relation's table is the related resource's own `table()`: its columns, filters and actions. It lists only the parent's rows. Because every row has the same foreign key, the table drops its filter on that column and its header actions (which act on the whole resource).

| Constructor | Rows |
| --- | --- |
| `Relation::has_many::<R>(foreign_key)` | The rows of resource `R` whose `foreign_key` holds the parent's key. |
| `Relation::belongs_to_many::<R, _>(Parent::relation)` | The rows of `R` linked through the join table of the `#[belongs_to_many]` relation, which must point at `R`'s model. |

| Method | Purpose |
| --- | --- |
| `label(text)` | The table's heading; defaults to the related resource's plural label. |
| `read_only()` | Many-to-many: hide Attach and Detach. Has-many: hide the actions that post to the parent. |
| `attach_label(column)` | The related column the Attach dialog shows and searches; defaults to the first of `title`, `name`, `label`, `email` the model has, else its key. |
| `nested()` | Also serve the related resource under the parent's URL. Has-many only. |

## Attach and detach

A many-to-many relation gets an **Attach** header button, which opens a dialog with a searchable multi-select of the records that are not linked yet, and a **Detach** action on each row and on the selected rows, after a confirmation. They only link and unlink; the related records are never created or deleted here. Both need the parent's `can_update`, which the edit page that shows the table needs anyway. Attach and detach are also MCP tools (`attach_records`, `detach_records`).

## Nested resources

`nested()` serves the related resource's pages under the parent:

```
/admin/authors/{author}/posts
/admin/authors/{author}/posts/create
/admin/authors/{author}/posts/{post}/edit
```

The nested pages list and reach only the parent's rows, set the foreign key on create and hide it from the form, and need the parent's `can_view` (and `can_update` to write). The parent's pages list them as tabs and the relation's table links to them. The related resource may also be registered on the panel at its own URL.

Widgets of the related resource show above the nested index only when they are built with `Widgets::scoped` and read `scope.query::<M>()`, so they count the parent's rows. See [Dashboard and widgets](dashboard.md).

## Gotchas

- Only one level nests: a nested resource's own nested relations are not served.
- `nested()` panics for a many-to-many relation (no foreign key to scope and set).
- The relation table appears on the edit page, so using it needs `can_update`, not only `can_view`.
- A `belongs_to_many` relation needs the macro attribute on the model (`#[belongs_to_many] pub posts: BelongsToMany<Post>`); the panel reads the join table from it.
