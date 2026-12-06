use std::collections::{BTreeMap, BTreeSet};

use super::schema::{ColumnHint, ModelField, ModelInfo, pascal, plural, snake, title};

pub struct Related {
    pub model: String,
    pub label: String,
}

pub struct Options {
    pub view: bool,
    pub tenanted_app: bool,
}

enum Kind {
    Text { max: usize, input: Option<&'static str> },
    Textarea,
    Number { integer: bool },
    Toggle,
    Date,
    DateTime,
    Json,
    Color,
    Image,
    Choice { options: Vec<(String, String)> },
    Related { model: String, label: String },
}

pub(super) struct Column<'a> {
    field: &'a ModelField,
    kind: Kind,
}

impl Column<'_> {
    fn required(&self) -> bool {
        !self.field.nullable && !matches!(self.kind, Kind::Toggle)
    }
}

const SKIPPED: [&str; 4] = ["id", "created_at", "updated_at", "deleted_at"];
const TENANT: [&str; 2] = ["team_id", "tenant_id"];

pub fn resource_stub(
    model: &ModelInfo,
    hints: &BTreeMap<String, ColumnHint>,
    related: &dyn Fn(&str) -> Option<Related>,
    options: &Options,
) -> String {
    let columns: Vec<Column> = model
        .fields
        .iter()
        .filter(|field| !SKIPPED.contains(&field.name.as_str()) && !TENANT.contains(&field.name.as_str()))
        .filter_map(|field| classify(field, hints.get(&field.name), related).map(|kind| Column { field, kind }))
        .collect();

    let name = &model.name;
    let mut admin = BTreeSet::from(["Form", "Resource", "Table", "TextColumn"]);
    let mut models = BTreeSet::from([name.clone()]);
    let mut imports = BTreeSet::new();
    let mut consts = String::new();

    let tenant = model.fields.iter().find(|field| TENANT.contains(&field.name.as_str()));
    let mut input = String::new();
    for column in &columns {
        let field = column.field;
        let ty = input_type(column, &mut imports);
        let ty = if field.nullable { format!("Option<{ty}>") } else { ty };
        input.push_str(&format!("pub {}: {ty},\n", field.name));
    }
    if let Some(tenant) = tenant {
        let ty = input_type_of(&tenant.ty, &mut imports);
        input.push_str(&format!("pub {}: Option<{ty}>,\n", tenant.name));
    }

    let mut form = String::from("form");
    let mut table = String::from("table.column(TextColumn::make(\"id\").label(\"ID\").sortable())");
    let mut entries = String::from("infolist.columns(2)");
    let mut searchable = true;

    for column in &columns {
        let field = column.field;
        let key = &field.name;
        let required = if column.required() { ".required()" } else { "" };

        let (form_field, table_column, entry) = match &column.kind {
            Kind::Text { max, input } => {
                admin.insert("TextInput");
                let input = input.map(|method| format!(".{method}()")).unwrap_or_default();
                let sort = if searchable && input.is_empty() {
                    searchable = false;
                    ".sortable().searchable()"
                } else {
                    ".sortable()"
                };
                let copy = if input.is_empty() { "" } else { ".copyable()" };
                admin.insert("TextEntry");
                (
                    format!("TextInput::make(\"{key}\"){input}{required}.max_length({max})"),
                    if input == ".password()" {
                        None
                    } else {
                        Some(format!("TextColumn::make(\"{key}\"){sort}"))
                    },
                    (input != ".password()").then(|| format!("TextEntry::make(\"{key}\"){copy}")),
                )
            }
            Kind::Textarea => {
                admin.extend(["Textarea", "TextEntry"]);
                (
                    format!("Textarea::make(\"{key}\").rows(4){required}.column_span_full()"),
                    None,
                    Some(format!("TextEntry::make(\"{key}\").column_span_full()")),
                )
            }
            Kind::Number { integer } => {
                admin.extend(["NumberInput", "TextEntry"]);
                let integer = if *integer { ".integer()" } else { "" };
                (
                    format!("NumberInput::make(\"{key}\"){integer}{required}"),
                    Some(format!("TextColumn::make(\"{key}\").sortable()")),
                    Some(format!("TextEntry::make(\"{key}\")")),
                )
            }
            Kind::Toggle => {
                admin.extend(["Toggle", "ToggleColumn", "BooleanEntry"]);
                (
                    format!("Toggle::make(\"{key}\")"),
                    Some(format!("ToggleColumn::make(\"{key}\")")),
                    Some(format!("BooleanEntry::make(\"{key}\")")),
                )
            }
            Kind::Date | Kind::DateTime => {
                let (picker, mode) = if matches!(column.kind, Kind::Date) {
                    ("DatePicker", "date")
                } else {
                    ("DateTimePicker", "date_time")
                };
                admin.extend([picker, "DateColumn", "TextEntry"]);
                (
                    format!("{picker}::make(\"{key}\"){required}"),
                    Some(format!("DateColumn::make(\"{key}\").{mode}().sortable().toggleable()")),
                    Some(format!("TextEntry::make(\"{key}\").{mode}()")),
                )
            }
            Kind::Json => {
                admin.extend(["KeyValue", "KeyValueEntry"]);
                (
                    format!("KeyValue::make(\"{key}\"){required}.column_span_full()"),
                    None,
                    Some(format!("KeyValueEntry::make(\"{key}\").column_span_full()")),
                )
            }
            Kind::Color => {
                admin.extend(["ColorPicker", "ColorColumn", "ColorEntry"]);
                (
                    format!("ColorPicker::make(\"{key}\"){required}"),
                    Some(format!("ColorColumn::make(\"{key}\").copyable()")),
                    Some(format!("ColorEntry::make(\"{key}\")")),
                )
            }
            Kind::Image => {
                admin.extend(["ImageUpload", "ImageColumn", "ImageEntry"]);
                (
                    format!(
                        "ImageUpload::make(\"{key}\"){required}.directory(\"{}\").column_span_full()",
                        model.table
                    ),
                    Some(format!("ImageColumn::make(\"{key}\").disk(\"public\").size(40)")),
                    Some(format!("ImageEntry::make(\"{key}\").disk(\"public\").size(160)")),
                )
            }
            Kind::Choice { options } => {
                let constant = format!("{}_OPTIONS", key.to_uppercase());
                let pairs: Vec<_> = options.iter().map(|(v, l)| format!("(\"{v}\", \"{l}\")")).collect();
                consts.push_str(&format!(
                    "const {constant}: [(&str, &str); {}] = [{}];\n",
                    pairs.len(),
                    pairs.join(", ")
                ));
                admin.extend(["Select", "BadgeColumn", "TextEntry"]);
                (
                    format!("Select::make(\"{key}\"){required}.options({constant})"),
                    Some(format!("BadgeColumn::make(\"{key}\")")),
                    Some(format!("TextEntry::make(\"{key}\").badge()")),
                )
            }
            Kind::Related { model: target, label } => {
                admin.extend(["Select", "TextEntry"]);
                models.insert(target.clone());
                let heading = title(key.trim_end_matches("_id"));
                (
                    format!(
                        "Select::make(\"{key}\").label(\"{heading}\"){required}.relationship::<{target}>(\"{label}\")"
                    ),
                    Some(format!(
                        "TextColumn::make(\"{key}\").label(\"{heading}\").relationship::<{target}>(\"{label}\").sortable()"
                    )),
                    Some(format!("TextEntry::make(\"{key}\").label(\"{heading}\")")),
                )
            }
        };

        form.push_str(&format!(".field({form_field})"));
        if let Some(table_column) = table_column {
            table.push_str(&format!(".column({table_column})"));
        }
        if let Some(entry) = entry {
            entries.push_str(&format!(".entry({entry})"));
        }
    }

    if model.has("created_at") {
        admin.extend(["DateColumn", "TextEntry"]);
        table.push_str(".column(DateColumn::make(\"created_at\").label(\"Created\").since().sortable().toggleable())");
        entries.push_str(".entry(TextEntry::make(\"created_at\").label(\"Created\").since())");
    }

    if columns.len() >= 4 {
        form = form.replacen("form", "form.columns(2)", 1);
    }

    if !options.view {
        for entry in ["TextEntry", "BooleanEntry", "ColorEntry", "ImageEntry", "KeyValueEntry"] {
            admin.remove(entry);
        }
    }

    let mut body = String::new();
    if options.tenanted_app && tenant.is_none() {
        body.push_str("\nfn scoped_to_tenant() -> bool { false }\n");
    }
    if options.view {
        admin.extend(["Infolist"]);
        body.push_str("\nfn has_view() -> bool { true }\n");
        body.push_str(&format!(
            "\nfn infolist(infolist: Infolist) -> Infolist {{ {entries} }}\n"
        ));
    }
    body.push_str(&format!("\nfn form(form: Form) -> Form {{ {form} }}\n"));
    body.push_str(&format!("\nfn table(table: Table) -> Table {{ {table} }}\n"));

    let mut out = String::new();
    let time: Vec<_> = imports
        .iter()
        .filter_map(|import| import.strip_prefix("laravel::time::"))
        .collect();
    match time.as_slice() {
        [] => {}
        [one] => out.push_str(&format!("use laravel::time::{one};\n")),
        many => out.push_str(&format!("use laravel::time::{{{}}};\n", many.join(", "))),
    }
    for import in imports.iter().filter(|import| !import.starts_with("laravel::time::")) {
        out.push_str(&format!("use {import};\n"));
    }
    out.push_str(&format!(
        "use laravel_admin::{{{}}};\n\n",
        admin.iter().copied().collect::<Vec<_>>().join(", ")
    ));
    out.push_str(&format!(
        "use crate::models::{{{}}};\n\n",
        models.iter().cloned().collect::<Vec<_>>().join(", ")
    ));
    out.push_str(&format!("pub struct {name}Resource;\n\n"));
    out.push_str(&format!(
        "#[laravel::input(fills = {name})]\n#[validate(anyone)]\npub struct {name}Input {{\n{input}}}\n\n"
    ));
    out.push_str(&consts);
    out.push('\n');
    out.push_str(&format!(
        "impl Resource for {name}Resource {{\ntype Model = {name};\ntype Input = {name}Input;\n{body}}}\n"
    ));
    out
}

fn classify(field: &ModelField, hint: Option<&ColumnHint>, related: &dyn Fn(&str) -> Option<Related>) -> Option<Kind> {
    let name = field.name.as_str();
    let kind = hint.map_or("", |hint| hint.kind.as_str());
    let length = hint.and_then(|hint| hint.length).unwrap_or(255);

    match field.inner() {
        "bool" => Some(Kind::Toggle),
        "String" => Some(classify_string(name, kind, length, hint)),
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" => {
            if let Some(stem) = name.strip_suffix("_id")
                && let Some(Related { model, label }) = related(stem)
            {
                return Some(Kind::Related { model, label });
            }
            Some(Kind::Number { integer: true })
        }
        "f32" | "f64" | "Decimal" | "numeric::Decimal" | "laravel::numeric::Decimal" => {
            Some(Kind::Number { integer: false })
        }
        "civil::Date" => Some(Kind::Date),
        "Timestamp" | "laravel::time::Timestamp" => Some(Kind::DateTime),
        "serde_json::Value" | "Value" => Some(Kind::Json),
        _ => None,
    }
}

fn classify_string(name: &str, kind: &str, length: usize, hint: Option<&ColumnHint>) -> Kind {
    let has = |words: &[&str]| {
        words
            .iter()
            .any(|word| name == *word || name.ends_with(&format!("_{word}")))
    };
    let input = |input| Kind::Text {
        max: length,
        input: Some(input),
    };

    if has(&["color", "colour"]) {
        Kind::Color
    } else if name.ends_with("_path") || has(&["image", "avatar", "photo", "logo", "cover", "thumbnail"]) {
        Kind::Image
    } else if has(&["email"]) {
        input("email")
    } else if has(&["password"]) {
        input("password")
    } else if has(&["url", "website", "link"]) {
        input("url")
    } else if has(&["phone", "tel"]) {
        input("tel")
    } else if has(&["status", "state", "type", "kind", "role"]) {
        let default = hint.and_then(|hint| hint.default.clone());
        let values = default.map_or_else(
            || vec!["active".to_string(), "inactive".into()],
            |default| vec![default],
        );
        Kind::Choice {
            options: values.into_iter().map(|value| (value.clone(), title(&value))).collect(),
        }
    } else if kind == "text"
        || kind == "long_text"
        || kind == "medium_text"
        || kind.is_empty()
            && has(&[
                "body",
                "description",
                "content",
                "notes",
                "summary",
                "bio",
                "excerpt",
                "message",
            ])
    {
        Kind::Textarea
    } else {
        Kind::Text {
            max: length,
            input: None,
        }
    }
}

fn input_type(column: &Column, imports: &mut BTreeSet<String>) -> String {
    if matches!(column.kind, Kind::Toggle) && !column.field.nullable {
        imports.insert("laravel::validation::Sometimes".into());
        return "Sometimes<bool>".into();
    }
    input_type_of(&column.field.ty, imports)
}

fn input_type_of(ty: &str, imports: &mut BTreeSet<String>) -> String {
    match ty {
        "Value" => "serde_json::Value".into(),
        "Timestamp" | "laravel::time::Timestamp" => {
            imports.insert("laravel::time::Timestamp".into());
            "Timestamp".into()
        }
        "Decimal" | "numeric::Decimal" | "laravel::numeric::Decimal" => {
            imports.insert("laravel::numeric::Decimal".into());
            "Decimal".into()
        }
        "civil::Date" => {
            imports.insert("laravel::time::civil".into());
            ty.into()
        }
        _ => ty.into(),
    }
}

pub fn resource_file_name(model: &str) -> String {
    plural(&snake(&pascal(model)))
}
