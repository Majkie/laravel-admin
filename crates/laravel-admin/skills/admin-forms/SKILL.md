---
name: admin-forms
description: Builds Laravel Admin forms: fields, layout components, validation, conditional visibility, live server-driven fields, dependent and relationship selects, uploads, rich text, repeaters, and wizards. Use when writing or changing a Resource's form() and Input struct, an action's dialog form, a FormPage, or any laravel_admin::Form.
---

# Admin Forms

Consult `<admin-docs>/forms.md` (locate via `.agents/skills/building-admin-panels/scripts/docs-path.sh`) for the full field catalog and every builder method. Check it before using a field method—names differ per field (`TextInput::max_value` vs. `NumberInput::max` vs. `DatePicker::max` taking ISO text).

The same `Form` is used by `Resource::form`, action dialogs (`Action::form`), form pages, and the tenant registration page.

## The Form and Its Input

```rust
use laravel::validation::Sometimes;
use laravel_admin::{Form, Section, Select, TextInput, Textarea, Toggle, field};

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct PostInput {
    pub title: String,
    pub slug: String,
    pub status: String,
    pub author_id: Option<i64>,
    pub featured: Sometimes<bool>,
    pub feature_reason: Option<String>,
}

fn form(form: Form) -> Form {
    form.columns(2)
        .field(
            Section::make("Content")
                .column_span_full()
                .columns(2)
                .field(TextInput::make("title").required().max_length(255).column_span_full())
                .field(TextInput::make("slug").required().unique(Post::slug))
                .field(Select::make("status").required().options([("draft", "Draft"), ("published", "Published")])),
        )
        .field(Select::make("author_id").relationship::<Author>("name"))
        .field(Toggle::make("featured"))
        .field(
            Textarea::make("feature_reason")
                .visible_when(field("featured").is_true())
                .required_when(field("featured").is_true()),
        )
}
```

- A field's name is the request key, the input's field, and the model's column. Keep the three in sync: when you add a form field, add it to the `Input` struct, or it is validated and then silently dropped.
- Validation rules live on the form fields (`required()`, `max_length(..)`, `unique(..)`, `rule(Rule::..)`), not as `#[validate(...)]` attributes on the input's fields. The form validates first; the input only decides what fills the model. The input still needs its struct-level `#[validate(anyone)]` or `#[validate(authenticated)]`.
- A field without `required()` is nullable—make it `Option<T>` on the input. Declare non-nullable booleans as `Sometimes<bool>`.
- Many-to-many fields (`MultiSelect::relationship`, `CheckboxList::relationship`) are **not** on the input. The panel syncs them to the join table after saving.
- Use `laravel::numeric::Decimal` for money, `civil::Date` for `DatePicker`, and `Timestamp` for `DateTimePicker` on the input.

## Building the Tree

- Chain mixed components with `.field(..)`. `.schema([..])` replaces everything and needs items of one type—wrap mixed items with `Component::from(..)`.
- Lay out with `Section`, `Grid`, `Fieldset`, `Tabs`/`Tab`, and `Wizard`/`Step`, sized by `columns(n)` on the parent and `column_span(n)`/`column_span_full()` on the child. Prefer a few `Section`s over a long flat form.
- Pick the field that matches the column: `Select` for a fixed set or a `belongs_to`, `Toggle`/`Checkbox` for booleans, `DatePicker`/`DateTimePicker` for dates, `TagsInput`/`KeyValue`/`Repeater` for JSON columns, `ImageUpload`/`FileUpload` for paths, `RichEditor` (sanitized HTML) or `MarkdownEditor` for long text.
- Option lists are `(value, label)` pairs and keep the value's JSON type: `.options([(1, "Ann"), (2, "Bob")])`. The submitted value must be one of them.

## Conditions vs. Closures

Reach for a declarative condition first. `field("name")` conditions run in the browser with no round trip and again on the server when validating:

```rust
.visible_when(field("status").eq("rejected"))
.disabled_when(field("locked").is_true())
.required_when(field("country_id").filled() & field("kind").is_in(["a", "b"]))
```

Use an async closure over `FormState` only for what a condition cannot express (`visible_using`, `disabled_using`, `after_state_updated`, `options_using`, `depends_on`). These make the field ask the server:

```rust
TextInput::make("title").live_on_blur().after_state_updated(|state| async move {
    if !state.filled("slug") {
        state.set("slug", slugify(&state.string("title")));
    }
    Ok(())
})
```

- Form closures are plain `async move` blocks—no `Box::pin`. (Action and column `authorize` closures are the ones that take a boxed future.)
- `state.set(..)` does not trigger the target field's own `after_state_updated`, so closures cannot loop.
- Limit re-runs with `reacts_to("country_id")`.
- A hidden or disabled field is not validated and its submitted value is ignored; the record keeps its stored value. Never rely on a hidden field's value reaching the `Input`—use `Hidden` to carry a value.

## Relationship & Dependent Selects

```rust
Select::make("author_id").relationship::<Author>("name")
MultiSelect::make("tags").relationship(Post::tags, "name")

Select::make("city_id")
    .relationship::<City>("name")
    .depends_on("country_id", |cities, state| async move {
        Ok(match state.get::<i64>("country_id") {
            Some(country) => cities.filter(col("country_id").eq(country)),
            None => cities.filter(col("id").eq(0)),
        })
    })
```

- A relationship select loads only the selected label with the page and searches the server as the user types. Add `.preload()` only for small tables.
- `MultiSelect::relationship` takes the `#[belongs_to_many]` relation on the model, not a type parameter.
- In a tenant panel a relationship select offers only the current tenant's rows; `.without_tenant_scope()` opts out.
- Let users create the related record inline with `.create_option_resource::<AuthorResource>()`.

## Uploads

```rust
ImageUpload::make("cover").max_size(2048).directory("posts/covers")
FileUpload::make("attachments").multiple().max_files(4).accepted_types(["application/pdf", ".csv"])
```

The saved value is a path (a list of paths with `multiple()`): `Option<String>` or a JSON column on the input. Sizes are kilobytes. `FileUpload` is private and `ImageUpload` public by default. Show the result with `ImageColumn::make("cover").disk("public")`. Removed files and the files of deleted records are deleted from disk unless the field says `keep_removed_files()`.

## Footguns

- `unique(..)` takes a model column (`Post::slug`), not a string. In a tenant panel it is unique per tenant; use `unique_without_tenant_scope` for the whole table.
- `TextInput` bounds are `min_value`/`max_value`; `NumberInput` uses `min`/`max` with numbers; date pickers take ISO text.
- The rich editor's sanitizer keeps only the tags its toolbar offers—a toolbar without `EditorTool::Link` saves no links.
- The tenant registration page has no option or live endpoints: keep its form to plain inputs.
- A standalone `Form` in your own handler needs `state_url(..)`/`options_url(..)` endpoints that call `form.state_update(request)`/`form.options(name, &request)`; resource, action, and form-page forms are wired for you.
