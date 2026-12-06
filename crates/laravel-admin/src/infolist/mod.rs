use serde_json::{Map, Value};

use crate::form::choice::text;
use crate::form::condition::Condition as FormCondition;
use crate::form::{Component, EditorTool, Field, Form, sanitize_html};
use crate::support::text::humanize;

const TEXT: &str = "text-entry";
const ICON: &str = "icon-entry";
const BOOLEAN: &str = "boolean-entry";
const IMAGE: &str = "image-entry";
const COLOR: &str = "color-entry";
const KEY_VALUE: &str = "key-value-entry";
const REPEATABLE: &str = "repeatable-entry";

#[derive(Debug, Clone, Default)]
pub struct Infolist {
    form: Form,
}

impl Infolist {
    #[must_use]
    pub fn make() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn columns(mut self, columns: u32) -> Self {
        self.form = self.form.columns(columns);
        self
    }

    #[must_use]
    pub fn schema<C: Into<Component>>(mut self, components: impl IntoIterator<Item = C>) -> Self {
        self.form = self.form.schema(components);
        self
    }

    #[must_use]
    pub fn entry(mut self, component: impl Into<Component>) -> Self {
        self.form = self.form.field(component);
        self
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.form.fields.is_empty()
    }

    pub(crate) async fn resolve(self, record: &Map<String, Value>) -> laravel::Result<Resolved> {
        let schema = serde_json::to_value(&self.form)?;
        let values = schema["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|field| field["name"].as_str())
            .map(|name| (name.to_owned(), path_value(record, name)))
            .collect();
        Resolved { schema, values }.with_images().await.map(Resolved::sanitized)
    }

    pub(crate) async fn derive(form: &Form, values: Map<String, Value>) -> laravel::Result<Resolved> {
        let mut schema = serde_json::to_value(form)?;
        let mut values = values;
        convert(&mut schema, &mut values);
        Resolved { schema, values }.with_images().await.map(Resolved::sanitized)
    }
}

#[derive(Debug)]
pub(crate) struct Resolved {
    pub schema: Value,
    pub values: Map<String, Value>,
}

impl Resolved {
    fn sanitized(mut self) -> Self {
        let rich: Vec<(String, bool)> = self.schema["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|field| {
                let html = match field["props"]["content"].as_str()? {
                    "html" => true,
                    "markdown" => false,
                    _ => return None,
                };
                Some((field["name"].as_str()?.to_owned(), html))
            })
            .collect();
        for (name, html) in rich {
            if let Some(value) = self.values.get_mut(&name) {
                clean_value(value, html);
            }
        }
        self
    }

    async fn with_images(mut self) -> laravel::Result<Self> {
        let images: Vec<(String, Value)> = self.schema["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|field| field["type"] == IMAGE)
            .filter_map(|field| Some((field["name"].as_str()?.to_owned(), field["props"].clone())))
            .collect();
        for (name, props) in images {
            let Some(value) = self.values.get(&name).cloned() else {
                continue;
            };
            let urls = match value {
                Value::Array(paths) => {
                    let mut urls = Vec::with_capacity(paths.len());
                    for path in &paths {
                        urls.push(image_url(&props, path).await);
                    }
                    Value::Array(urls)
                }
                single => image_url(&props, &single).await,
            };
            self.values.insert(name, urls);
        }
        Ok(self)
    }
}

fn clean_value(value: &mut Value, html: bool) {
    match value {
        Value::String(text) => {
            let cleaned = sanitize_html(text, &EditorTool::ALL);
            *text = if html {
                cleaned
            } else {
                cleaned.replace("&gt;", ">").replace("&amp;", "&")
            };
        }
        Value::Array(items) => items.iter_mut().for_each(|item| clean_value(item, html)),
        _ => {}
    }
}

async fn image_url(props: &Value, path: &Value) -> Value {
    let Some(path) = path.as_str().filter(|path| !path.is_empty()) else {
        return Value::Null;
    };
    if path.starts_with("http") || path.starts_with('/') {
        return path.into();
    }
    if let Some(files) = props["files"].as_array() {
        return files
            .iter()
            .find(|file| file["path"] == path)
            .map_or(Value::Null, |file| file["url"].clone());
    }
    let disk = props["disk"].as_str().unwrap_or("public");
    let public = props["visibility"].as_str() != Some("private");
    crate::uploads::url_of(disk, path, public)
        .await
        .map_or(Value::Null, Value::String)
}

fn path_value(record: &Map<String, Value>, path: &str) -> Value {
    let segments: Vec<&str> = path.split('.').collect();
    let Some((first, rest)) = segments.split_first() else {
        return Value::Null;
    };
    descend(record.get(*first).cloned().unwrap_or(Value::Null), rest)
}

fn descend(value: Value, rest: &[&str]) -> Value {
    let Some((head, tail)) = rest.split_first() else {
        return value;
    };
    match value {
        Value::Object(map) => descend(map.get(*head).cloned().unwrap_or(Value::Null), tail),
        Value::Array(items) => Value::Array(items.into_iter().map(|item| descend(item, rest)).collect()),
        _ => Value::Null,
    }
}

fn label_of(name: &str) -> String {
    humanize(&name.replace('.', " "))
}

fn convert(schema: &mut Value, values: &mut Map<String, Value>) {
    let mut dropped = Vec::new();
    if let Some(fields) = schema["fields"].as_array_mut() {
        for field in fields.iter_mut() {
            let Some(name) = field["name"].as_str().map(str::to_owned) else {
                continue;
            };
            if !convert_field(field, values.get_mut(&name)) {
                dropped.push(name);
            }
        }
        fields.retain(|field| !dropped.iter().any(|name| field["name"] == name.as_str()));
    }
    for name in &dropped {
        values.remove(name);
    }
    if let Some(layout) = schema["layout"].as_array_mut() {
        prune(layout, &dropped);
    }
}

fn prune(nodes: &mut Vec<Value>, dropped: &[String]) {
    nodes.retain(|node| !(node["type"] == "field" && dropped.iter().any(|name| node["name"] == name.as_str())));
    for node in nodes {
        if let Some(children) = node["children"].as_array_mut() {
            prune(children, dropped);
        }
        if let Some(tabs) = node["tabs"].as_array_mut() {
            for tab in tabs {
                if let Some(children) = tab["children"].as_array_mut() {
                    prune(children, dropped);
                }
            }
        }
    }
}

fn convert_field(field: &mut Value, value: Option<&mut Value>) -> bool {
    let kind = field["type"].as_str().unwrap_or_default().to_owned();
    let multiple = field["props"]["multiple"] == true;
    let target = match kind.as_str() {
        "hidden" | "placeholder" => return false,
        "text" | "textarea" | "number" | "time" => TEXT,
        "date" | "datetime" => {
            set_prop(field, "format", kind.as_str().into());
            TEXT
        }
        "checkbox" | "toggle" => BOOLEAN,
        "select" | "radio" | "toggle-buttons" | "multiselect" | "checkbox-list" => {
            narrow_options(field, value.as_deref());
            if multiple || kind == "multiselect" {
                set_prop(field, "badge", true.into());
            }
            TEXT
        }
        "tags" => {
            set_prop(field, "badge", true.into());
            TEXT
        }
        "color" => COLOR,
        "image-upload" => IMAGE,
        "file-upload" => {
            if let Some(value) = value {
                *value = file_names(field, value);
            }
            set_prop(field, "badge", true.into());
            TEXT
        }
        "key-value" => KEY_VALUE,
        "repeater" => {
            if let Some(value) = value {
                convert_items(field, value);
            }
            REPEATABLE
        }
        _ => return true,
    };
    if kind == "textarea" {
        set_prop(field, "wrap", true.into());
    }
    if field["props"]["inputType"] == "url" {
        set_prop(field, "url", true.into());
    }
    if let Some(object) = field.as_object_mut() {
        object.insert("type".into(), target.into());
        object.remove("live");
        object.remove("disabledWhen");
        object.remove("requiredWhen");
    }
    true
}

fn set_prop(field: &mut Value, key: &str, value: Value) {
    if let Some(props) = field["props"].as_object_mut() {
        props.insert(key.into(), value);
    }
}

fn narrow_options(field: &mut Value, value: Option<&Value>) {
    let selected: Vec<String> = match value {
        Some(Value::Array(items)) => items.iter().map(text).collect(),
        Some(Value::Null) | None => Vec::new(),
        Some(single) => vec![text(single)],
    };
    if let Some(options) = field["props"]["options"].as_array_mut() {
        options.retain(|option| selected.contains(&text(&option["value"])));
    }
}

fn file_names(field: &Value, value: &Value) -> Value {
    let name_of = |path: &Value| {
        let path = path.as_str().unwrap_or_default();
        field["props"]["files"]
            .as_array()
            .and_then(|files| files.iter().find(|file| file["path"] == path))
            .and_then(|file| file["name"].as_str())
            .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path))
            .to_owned()
    };
    match value {
        Value::Array(paths) => Value::Array(paths.iter().map(|path| name_of(path).into()).collect()),
        Value::String(_) => Value::Array(vec![name_of(value).into()]),
        _ => Value::Null,
    }
}

fn convert_items(field: &mut Value, value: &mut Value) {
    let Some(schema) = field.get("schema").cloned() else {
        return;
    };
    if let Some(items) = value.as_array_mut() {
        for item in items {
            if let Value::Object(values) = item {
                let mut nested = schema.clone();
                convert(&mut nested, values);
            }
        }
    }
    let mut structure = schema;
    convert(&mut structure, &mut Map::new());
    if let Some(object) = field.as_object_mut() {
        object.remove("schema");
    }
    set_prop(field, "itemSchema", structure);
}

macro_rules! entry_builder {
    ($name:ident, $kind:expr) => {
        #[derive(Debug, Clone)]
        pub struct $name(Field);

        impl $name {
            pub fn make(name: impl Into<String>) -> Self {
                let name = name.into();
                let label = label_of(&name);
                Self(Field::new($kind, name).label(label))
            }

            #[must_use]
            pub fn label(self, label: impl Into<String>) -> Self {
                Self(self.0.label(label))
            }

            #[must_use]
            pub fn hint(self, hint: impl Into<String>) -> Self {
                Self(self.0.helper_text(hint))
            }

            #[must_use]
            pub fn placeholder(self, placeholder: impl Into<String>) -> Self {
                Self(self.0.placeholder(placeholder))
            }

            #[must_use]
            pub fn column_span(self, columns: u32) -> Self {
                Self(self.0.column_span(columns))
            }

            #[must_use]
            pub fn column_span_full(self) -> Self {
                Self(self.0.column_span_full())
            }

            #[must_use]
            pub fn visible_when(self, condition: FormCondition) -> Self {
                Self(self.0.visible_when(condition))
            }

            #[must_use]
            pub fn prop(self, key: impl Into<String>, value: impl Into<Value>) -> Self {
                Self(self.0.prop(key, value))
            }
        }

        impl From<$name> for Field {
            fn from(entry: $name) -> Self {
                entry.0
            }
        }

        impl From<$name> for Component {
            fn from(entry: $name) -> Self {
                Self::from(entry.0)
            }
        }
    };
}

fn pairs<V: Into<String>, C: Into<Value>>(pairs: impl IntoIterator<Item = (V, C)>) -> Map<String, Value> {
    pairs
        .into_iter()
        .map(|(value, color)| (value.into(), color.into()))
        .collect()
}

entry_builder!(TextEntry, TEXT);

impl TextEntry {
    #[must_use]
    pub fn badge(self) -> Self {
        self.prop("badge", true)
    }

    #[must_use]
    pub fn colors<V: Into<String>, C: Into<String>>(self, colors: impl IntoIterator<Item = (V, C)>) -> Self {
        let colors: Map<String, Value> = pairs(colors.into_iter().map(|(value, color)| (value, color.into())));
        self.prop("badge", true).prop("colors", colors)
    }

    #[must_use]
    pub fn options<V: Into<Value>, L: Into<String>>(self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        let options: Vec<Value> = options
            .into_iter()
            .map(|(value, label)| serde_json::json!({ "value": value.into(), "label": label.into() }))
            .collect();
        self.prop("options", options)
    }

    #[must_use]
    pub fn copyable(self) -> Self {
        self.prop("copyable", true)
    }

    #[must_use]
    pub fn date(self) -> Self {
        self.prop("format", "date")
    }

    #[must_use]
    pub fn date_time(self) -> Self {
        self.prop("format", "datetime")
    }

    #[must_use]
    pub fn since(self) -> Self {
        self.prop("format", "since")
    }

    #[must_use]
    pub fn timezone(self, timezone: impl Into<String>) -> Self {
        self.prop("timezone", crate::i18n::timezone::checked(timezone))
    }

    #[must_use]
    pub fn money(self, currency: impl Into<String>) -> Self {
        self.prop("format", "money").prop("currency", currency.into())
    }

    #[must_use]
    pub fn money_cents(self, currency: impl Into<String>) -> Self {
        self.money(currency).prop("divideBy", 100)
    }

    #[must_use]
    pub fn numeric(self, decimals: u32) -> Self {
        self.prop("format", "number").prop("decimals", decimals)
    }

    #[must_use]
    pub fn url(self) -> Self {
        self.prop("url", true)
    }

    #[must_use]
    pub fn url_to(self, url: impl Into<String>) -> Self {
        self.prop("url", url.into())
    }

    #[must_use]
    pub fn open_in_new_tab(self) -> Self {
        self.prop("newTab", true)
    }

    #[must_use]
    pub fn markdown(self) -> Self {
        self.prop("content", "markdown")
    }

    #[must_use]
    pub fn html(self) -> Self {
        self.prop("content", "html")
    }

    #[must_use]
    pub fn limit(self, characters: usize) -> Self {
        self.prop("limit", characters)
    }

    #[must_use]
    pub fn prefix(self, prefix: impl Into<String>) -> Self {
        self.prop("prefix", prefix.into())
    }

    #[must_use]
    pub fn suffix(self, suffix: impl Into<String>) -> Self {
        self.prop("suffix", suffix.into())
    }

    #[must_use]
    pub fn bulleted(self) -> Self {
        self.prop("bulleted", true)
    }

    #[must_use]
    pub fn wrap(self) -> Self {
        self.prop("wrap", true)
    }

    #[must_use]
    pub fn bold(self) -> Self {
        self.prop("bold", true)
    }
}

entry_builder!(IconEntry, ICON);

impl IconEntry {
    #[must_use]
    pub fn icons<V: Into<String>, I: Into<String>>(self, icons: impl IntoIterator<Item = (V, I)>) -> Self {
        let icons: Map<String, Value> = pairs(icons.into_iter().map(|(value, icon)| (value, icon.into())));
        self.prop("icons", icons)
    }

    #[must_use]
    pub fn colors<V: Into<String>, C: Into<String>>(self, colors: impl IntoIterator<Item = (V, C)>) -> Self {
        let colors: Map<String, Value> = pairs(colors.into_iter().map(|(value, color)| (value, color.into())));
        self.prop("colors", colors)
    }

    #[must_use]
    pub fn boolean(self) -> Self {
        self.prop("boolean", true)
    }
}

entry_builder!(BooleanEntry, BOOLEAN);

impl BooleanEntry {
    #[must_use]
    pub fn labels(self, on: impl Into<String>, off: impl Into<String>) -> Self {
        self.prop("onLabel", on.into()).prop("offLabel", off.into())
    }
}

entry_builder!(ImageEntry, IMAGE);

impl ImageEntry {
    #[must_use]
    pub fn disk(self, disk: impl Into<String>) -> Self {
        self.prop("disk", disk.into())
    }

    #[must_use]
    pub fn private(self) -> Self {
        self.prop("visibility", "private")
    }

    #[must_use]
    pub fn size(self, pixels: u32) -> Self {
        self.prop("size", pixels)
    }

    #[must_use]
    pub fn circular(self) -> Self {
        self.prop("shape", "circle")
    }
}

entry_builder!(ColorEntry, COLOR);

impl ColorEntry {
    #[must_use]
    pub fn copyable(self) -> Self {
        self.prop("copyable", true)
    }
}

entry_builder!(KeyValueEntry, KEY_VALUE);

impl KeyValueEntry {
    #[must_use]
    pub fn key_label(self, label: impl Into<String>) -> Self {
        self.prop("keyLabel", label.into())
    }

    #[must_use]
    pub fn value_label(self, label: impl Into<String>) -> Self {
        self.prop("valueLabel", label.into())
    }
}

entry_builder!(RepeatableEntry, REPEATABLE);

impl RepeatableEntry {
    #[must_use]
    pub fn schema<C: Into<Component>>(self, entries: impl IntoIterator<Item = C>) -> Self {
        let form = Form::make().schema(entries);
        let schema = serde_json::to_value(form).unwrap_or_default();
        self.prop("itemSchema", schema)
    }

    #[must_use]
    pub fn grid(self, columns: u32) -> Self {
        self.prop("columns", columns.clamp(1, 4))
    }
}

#[cfg(test)]
mod tests;
