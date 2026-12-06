# Forms

A form is a tree of fields and layout components. `Resource::form`, action dialogs, form pages and the tenant registration page all use the same `Form`.

```rust
use laravel_admin::{Form, Section, Select, TextInput, Textarea, Toggle, field};

fn form(form: Form) -> Form {
    form.columns(2)
        .field(
            Section::make("Content")
                .column_span_full()
                .field(TextInput::make("title").required().max_length(255).column_span_full())
                .field(TextInput::make("slug").unique(Post::slug))
                .field(Select::make("status").required().options([("draft", "Draft"), ("published", "Published")])),
        )
        .field(Toggle::make("featured").on_label("In the spotlight"))
        .field(
            Textarea::make("feature_reason")
                .visible_when(field("featured").is_true())
                .required_when(field("featured").is_true()),
        )
}
```

`Form::make()`, `.field(component)` (append one), `.schema([...])` (replace all; every item must be the same type, so wrap mixed items with `Component::from(..)`), `.component(..)` (same as `field`), `.columns(n)` (1 to 6; one column on a phone).

A field's name is the key in the request and the model's column. Only the fields the `Input` type declares fill the model. Many-to-many fields (`MultiSelect::relationship`, `CheckboxList::relationship`) are not on the input: the panel syncs them to the join table after the model is saved.

## Options every field has

Every field builder has these. Layout components have `column_span`, `column_span_full`, `columns`, `visible_when` only.

| Method | Purpose |
| --- | --- |
| `label(text)` | Defaults to the humanized name. |
| `required()` | Not blank. Fields without it are nullable. |
| `placeholder(text)`, `helper_text(text)` | Shown in the control and under it. |
| `default(value)` | The initial value on the create page. |
| `rule(Rule)`, `rules([Rule])` | The framework's `laravel::validation::Rule`, such as `Rule::max_length(255)`. |
| `column_span(n)`, `column_span_full()` | Width in the parent's grid. |
| `visible_when(c)`, `disabled_when(c)`, `required_when(c)` | Declarative conditions, evaluated in the browser and again on the server. |
| `visible_using(f)`, `disabled_using(f)` | Async closure over `FormState`, for what conditions cannot express. |
| `live()`, `live_on_blur()`, `live_debounced(ms)` | Ask the server when the field changes or blurs, and validate its rules there. |
| `after_state_updated(f)` | Async closure that sets other fields. Makes the field live without validating. |
| `reacts_to(names)` | Re-run this field's closures only when those fields change. |
| `unique(Model::column)`, `unique_without_tenant_scope(Model::column)` | Unique in the table, ignoring the record being edited. Live on blur. In a tenant panel `unique` is per tenant. |

On a raw `Field` (what `Field::from(builder)` or `Field::new(kind, name)` returns) there is also `prop(key, value)` to set a component prop. `Field::new("color-scale", "rating")` renders the frontend component registered with `fields.register('color-scale', ..)`.

## Fields

| Field | Saves | Specific methods |
| --- | --- | --- |
| `TextInput` | text | `max_length`, `character_count` (shows "0 / 255" under the input), `min_length`, `email`, `url`, `tel`, `password`, `prefix`, `suffix`, `numeric`, `min_value`, `max_value` |
| `Textarea` | text | `rows`, `max_length` |
| `NumberInput` | number as typed (decimals keep their digits) | `min`, `max`, `step`, `integer`, `prefix`, `suffix` |
| `Select` | one option | `options`, `relationship::<Model>(label)`, `preload`, `without_tenant_scope`, `options_using`, `depends_on`, create-option methods |
| `MultiSelect` | list of keys, synced to a join table | `relationship(Model::relation, label)`, `preload`, `without_tenant_scope`, create-option methods |
| `Checkbox` | bool | none |
| `Toggle` | bool | `on_label`, `off_label` |
| `Radio` | one option | `options`, `inline`, `descriptions` |
| `CheckboxList` | list of values | `options`, `relationship(Model::relation, label)`, `columns`, `min_items`, `max_items` |
| `ToggleButtons` | one value, or a list | `options`, `multiple` |
| `DatePicker` | `YYYY-MM-DD` (`civil::Date`) | `min`, `max` (ISO text), `min_today`, `max_today` |
| `DateTimePicker` | RFC 3339 UTC (`Timestamp`) | `min`, `max`, `timezone(iana)`, `browser_timezone` |
| `TimePicker` | `HH:MM` | `seconds` |
| `ColorPicker` | `#rrggbb` | `swatches` |
| `TagsInput` | list of text (fits a JSON column) | `suggestions`, `max_tags`, `min_tags`, `tag_max_length` |
| `KeyValue` | JSON object of text to text | `labels(key, value)`, `add_label`, `max_items` |
| `Repeater` | JSON list of objects | `schema`, `columns`, `item_label`, `add_label`, `min_items`, `max_items`, `reorderable(bool)` |
| `FileUpload`, `ImageUpload` | a path, or a list with `multiple` | see [Uploads](#uploads) |
| `RichEditor` | sanitized HTML | `toolbar`, `without_toolbar`, `rows`, `max_length` |
| `MarkdownEditor` | Markdown text | `toolbar`, `without_toolbar`, `rows`, `max_length` |
| `Hidden` | a value the form carries | none |
| `Placeholder` | nothing (display only) | `content`, `content_using` |

Options are `(value, label)` pairs and values keep their JSON type: `Select::make("author_id").options([(1, "Ann"), (2, "Bob")])`. The submitted value must be one of them.

A `Repeater` validates each item with its own fields' rules and reports failures under the item's path (`items.2.name`). Conditions inside a repeater read the item's own values.

## Layout

| Component | Notes |
| --- | --- |
| `Section::make(heading)` | A card. `description`, `icon`, `collapsible`, `collapsed`, `columns`, `column_span`, `column_span_full`, `visible_when`, `schema`, `field`. A collapsible section that holds an error opens by itself. |
| `Grid::make(columns)` | A grid without a card. |
| `Fieldset::make(label)` | Fields under a legend. |
| `Tabs::make()` with `Tab::make(label)` | `Tabs::tab(tab)` or `Tabs::tabs([..])`; a `Tab` has `schema`, `icon`, `columns`, `visible_when`. A tab with an error opens after a failed submit. |
| `Wizard::make([Step::make(..), ..])` | Multi-step form. |

Mixed components go through `.field(..)`; to put them in `.schema([..])` convert them with `Component::from(..)`.

### Wizard

```rust
form.field(Wizard::make([
    Step::make("Team")
        .description("What do you call it?")
        .icon("building")
        .field(TextInput::make("name").required().max_length(255)),
    Step::make("Address")
        .description("Where does it live?")
        .icon("globe")
        .field(TextInput::make("slug").required().max_length(255)),
]))
```

`Wizard` also has `step(step)`, `skippable()` (any step can be opened; otherwise each step must validate before the next opens, which asks the server), `start_on(n)` (1-based), `query_param(name)` (default `step`; the current step lives in the URL), `column_span`, `visible_when`. A `Step` has `description`, `icon`, `schema`, `field`, `columns`, `visible_when`; a hidden step is skipped.

## Conditions

`field(name)` starts a condition on another field's current value. Conditions are serializable expressions: the browser evaluates them with no round trip, and the server evaluates the same expression when validating. A hidden or disabled field is not validated and its submitted value is ignored; the record keeps its stored value.

```rust
field("status").eq("rejected")
field("country_id").filled() & field("kind").is_in(["a", "b"])
!field("featured").is_true()
```

| Method | Meaning |
| --- | --- |
| `eq`, `ne` | Equals, compared as text. |
| `is_in`, `not_in` | Value is (not) one of the list; for a list value, any item. |
| `filled`, `blank` | Has a value / missing, null, empty text or empty list. |
| `is_true`, `is_false` | Checked / not `true`. |
| `gt`, `gte`, `lt`, `lte` | Number or text comparison. |
| `contains` | A list has the item, or text contains it. |

Combine with `&`, `|`, `!`, or `.and(..)`, `.or(..)`, `.not()`, `Condition::all([..])`, `Condition::any([..])`. `Condition::eval(&values)` and `Condition::fields()` run it in Rust.

## Server-driven reactivity

Closures receive a `FormState` and are async with no `Box::pin`. The browser asks a JSON endpoint with `{ state, previous, changed, validate }`, aborts a stale request when a newer one starts and never overwrites a field the user edited after asking. Resource, action and form-page forms have the endpoint wired for you; a standalone `Form` needs `state_url(..)` pointing at a handler that calls `form.state_update(request)`.

```rust
TextInput::make("title").after_state_updated(|state| async move {
    let previous = state.old::<String>("title").unwrap_or_default();
    if state.string("slug") == slugify(&previous) {
        state.set("slug", slugify(&state.string("title")));
    }
    Ok(())
})
```

| `FormState` | Returns |
| --- | --- |
| `get::<T>(name)` | The value as `T`, `None` when missing, null or not a `T`. Text converts to numbers and booleans. |
| `value(name)`, `values()` | Raw JSON. |
| `string(name)`, `bool(name)`, `filled(name)` | Convenience reads. |
| `old::<T>(name)`, `changed()`, `was_changed(name)` | What changed since the last answer. |
| `set(name, value)`, `clear(name)` | Writes back to the browser. Setting does not run the target field's own `after_state_updated`, so closures cannot loop. |
| `request()`, `record::<M>()`, `record_key()` | The request, and the record being edited (`None` on create). |

### Dependent selects

Two ways. `depends_on` scopes a relationship select by other fields:

```rust
Select::make("city_id")
    .relationship::<City>("name")
    .depends_on("country_id", |cities, state| async move {
        Ok(match state.get::<i64>("country_id") {
            Some(country) => cities.filter(col("country_id").eq(country)),
            None => cities.filter(col("id").eq(0)),
        })
    })
```

`options_using` computes static-style options from the state (and `reacts_to` limits when it re-runs):

```rust
Select::make("city_id")
    .reacts_to("country_id")
    .options_using(|state| async move {
        let cities = City::query().filter(City::country_id.eq(state.get::<i64>("country_id"))).get().await?;
        Ok(cities.into_iter().map(|city| (city.id, city.name)).collect())
    })
```

Both clear a value that the new options no longer include, and both are re-checked on submit.

## Relationship selects

`Select::make("author_id").relationship::<Author>("name")` loads only the selected row's label with the page and searches on the server as the user types, 25 rows at a time. The submitted key must exist (one query). `.preload()` ships every row in the page, for a small table. In a tenant panel only the current tenant's rows are offered; `.without_tenant_scope()` opts out.

`MultiSelect::make("tags").relationship(Post::tags, "name")` takes the `#[belongs_to_many]` relation on the model and saves to its join table.

## Create option on selects

Let users create the related record from the select's dropdown:

```rust
Select::make("author_id")
    .label("Author")
    .relationship::<Author>("name")
    .create_option_resource::<AuthorResource>()
```

| Method | Purpose |
| --- | --- |
| `create_option_resource::<R>()` | Use resource `R`'s form, input, `can_create` and (when the panel logs activity) its audit entry. |
| `create_option_using(\|state\| async { Ok(model) })` | Build the record yourself from the dialog's `FormState`; it returns the created model. |
| `create_option_form(\|form\| form)` | Edit the dialog's form, such as removing fields. Does nothing alone. |
| `create_option_label(text)` | The menu entry's text; defaults to "Create {label}". |
| `create_option_authorize(\|request\| Box::pin(async { Ok(true) }))` | Replaces `can_create` as the check. |

Both `Select` and `MultiSelect` have them. The option only exists once `create_option_resource` or `create_option_using` is set. The dialog's form supports live fields too.

## Uploads

```rust
ImageUpload::make("cover").max_size(2048).directory("posts/covers")
FileUpload::make("attachments")
    .multiple()
    .reorderable()
    .max_files(4)
    .max_size(5 * 1024)
    .accepted_types(["application/pdf", ".csv", "image/*"])
    .directory("posts/attachments")
```

The browser uploads each file as soon as it is dropped to the panel's temporary endpoint and submits a token. Validation checks the token against the field's limits and moves the file to the field's disk and directory; the saved value is the path. A path that did not come through the panel is rejected, except the ones the edited record already holds.

| Method | Purpose |
| --- | --- |
| `disk(name)` | Defaults to `public` for public fields and `local` for private ones. |
| `directory(path)` | Default `uploads`. |
| `visibility(Visibility)`, `public()`, `private()` | `FileUpload` is private by default, `ImageUpload` public. |
| `multiple()`, `reorderable()`, `min_files(n)`, `max_files(n)` | Lists. |
| `max_size(kb)`, `min_size(kb)` | In kilobytes, checked on drop and on save. |
| `accepted_types([..])` | MIME types, families (`image/*`) and extensions (`.csv`). The server checks the file's contents, not the name. |
| `image_preview(bool)` | On by default for `ImageUpload`; it never accepts SVG. |
| `keep_removed_files()` | By default a removed file, or the files of a deleted record, are deleted from the disk. |

Raise the global limit (16 MB by default) with `Panel::max_upload_size(megabytes)`. Temporary files live on the `local` disk under `admin-uploads/tmp` and an hourly scheduled task deletes the ones older than a day; `laravel_admin::prune_uploads(age)` runs it by hand.

## Rich text and Markdown

```rust
RichEditor::make("summary")
    .toolbar([EditorTool::Bold, EditorTool::Italic, EditorTool::Link, EditorTool::BulletList])
    .rows(10)
MarkdownEditor::make("notes").rows(12)
```

`EditorTool` is `Bold`, `Italic`, `Underline`, `Strike`, `Link`, `Heading`, `BulletList`, `OrderedList`, `Blockquote`, `Code`, `CodeBlock`, `HorizontalRule`, `Undo`, `Redo` (`EditorTool::ALL`). The rich editor's server-side sanitizer keeps only the tags the toolbar offers: a toolbar without `Link` saves no links whatever the browser sent. `sanitize_html(html, &tools)` is public. The Markdown editor saves the text as typed; render it with `TextEntry::markdown()` on an infolist.

## Standalone use

A form works in any handler: `form.validate(&request).await?` returns the validated values, `form.resolve().await?` loads relationship options before it is rendered, `form.options_url(..)` and `form.state_url(..)` point the control at your endpoints (`form.options(name, &request)` and `form.state_update(request)` answer them).

## Gotchas

- Hidden and disabled fields are dropped from the submitted data and keep the record's stored value; do not rely on a hidden field's value arriving in the `Input`.
- Non-nullable boolean columns: the generator and the playground declare them `Sometimes<bool>` on the input (`laravel::validation::Sometimes`), so an input that omits the value does not overwrite it.
- `unique(..)` takes a model column (`Post::slug`), not a string. It validates on blur and again on submit.
- `schema([..])` needs one item type. `Form::field` chains mixed types without conversion.
- Relationship fields inside the tenant registration page cannot search or react: that page has no endpoints, so keep its form to plain inputs.
- `min`/`max` mean different things per field: `NumberInput` takes numbers, `DatePicker` and `DateTimePicker` take ISO text, `TextInput` calls them `min_value`/`max_value`.
