use serde_json::{Map, Value, json};

use super::rules::Constraints;
use crate::form::choice::text;
use crate::form::{Field, Form};

const UNSUPPORTED: [&str; 3] = ["file-upload", "image-upload", "placeholder"];

pub(crate) fn is_writable(field: &Field) -> bool {
    !UNSUPPORTED.contains(&field.kind.as_str())
}

pub(crate) fn object_schema(form: &Form, partial: bool) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for field in form.fields.iter().filter(|field| is_writable(field)) {
        properties.insert(field.name.clone(), field_schema(field));
        let unconditional = field.visible_when.is_none() && field.disabled_when.is_none();
        if field.required && unconditional && field.default.is_none() && !partial {
            required.push(Value::String(field.name.clone()));
        }
    }
    let mut schema = json!({
        "type": "object",
        "properties": properties,
        "additionalProperties": false,
    });
    if !required.is_empty() {
        schema["required"] = Value::Array(required);
    }
    schema
}

pub(crate) fn describe_fields(form: &Form) -> Vec<Value> {
    form.fields
        .iter()
        .filter(|field| field.kind != "placeholder")
        .map(|field| {
            let writable = is_writable(field);
            let mut described = json!({
                "name": field.name,
                "label": field.label,
                "component": field.kind,
                "required": field.required,
                "writable": writable && !field.secret(),
            });
            if writable {
                described["schema"] = field_schema(field);
            } else {
                described["note"] = "File uploads are not available over MCP.".into();
            }
            if let Some(default) = &field.default {
                described["default"] = default.clone();
            }
            for (key, condition) in [
                ("visibleWhen", &field.visible_when),
                ("disabledWhen", &field.disabled_when),
                ("requiredWhen", &field.required_when),
            ] {
                if let Some(condition) = condition
                    .as_ref()
                    .and_then(|condition| serde_json::to_value(condition).ok())
                {
                    described[key] = condition;
                }
            }
            described
        })
        .collect()
}

pub(crate) fn field_schema(field: &Field) -> Value {
    let traits = field.traits();
    let constraints = Constraints::of(&field.rules);
    let mut schema = Map::new();
    let options = static_options(field);
    let many = field.multiple() || traits.to_many;

    match field.kind.as_str() {
        "checkbox" | "toggle" => {
            schema.insert("type".into(), "boolean".into());
        }
        "number" => number(&mut schema, field, &constraints),
        "text" if field.props.get("inputType").and_then(Value::as_str) == Some("number") => {
            number(&mut schema, field, &constraints);
        }
        "tags" => {
            let each = Constraints::of(traits.each_rules);
            let mut items = json!({ "type": "string" });
            if let Some(object) = items.as_object_mut() {
                each.apply_to_string(object);
            }
            schema.insert("type".into(), "array".into());
            schema.insert("items".into(), items);
            constraints.apply_to_array(&mut schema);
        }
        "key-value" => {
            schema.insert("type".into(), "object".into());
            schema.insert("additionalProperties".into(), json!({ "type": "string" }));
        }
        "repeater" => {
            schema.insert("type".into(), "array".into());
            if let Some(nested) = traits.nested {
                schema.insert("items".into(), object_schema(nested, false));
            }
            constraints.apply_to_array(&mut schema);
        }
        _ if traits.related_table.is_some() => {
            let key = json!({ "type": ["integer", "string"] });
            if traits.to_many {
                schema.insert("type".into(), "array".into());
                schema.insert("items".into(), key);
                constraints.apply_to_array(&mut schema);
            } else {
                schema = key.as_object().cloned().unwrap_or_default();
            }
        }
        _ if options.is_some() || traits.computed_options => {
            let values = options.clone().unwrap_or_default();
            let item = enum_schema(&values);
            if many {
                schema.insert("type".into(), "array".into());
                schema.insert("items".into(), item);
                constraints.apply_to_array(&mut schema);
            } else {
                schema = item.as_object().cloned().unwrap_or_default();
            }
        }
        _ => {
            schema.insert("type".into(), "string".into());
            constraints.apply_to_string(&mut schema);
            if let Some(allowed) = &constraints.one_of {
                schema.insert("enum".into(), json!(allowed));
            }
            if field.kind == "time" {
                schema.insert("pattern".into(), "^([01][0-9]|2[0-3]):[0-5][0-9](:[0-5][0-9])?$".into());
            }
        }
    }
    if field.secret() {
        schema.insert("writeOnly".into(), true.into());
    }
    if !field.required && !schema.contains_key("enum") {
        nullable(&mut schema);
    }
    if let Some(description) = describe(field, &constraints, traits.related_table, traits.computed_options) {
        schema.insert("description".into(), description.into());
    }
    if let Some(default) = &field.default {
        schema.insert("default".into(), default.clone());
    }
    Value::Object(schema)
}

fn number(schema: &mut Map<String, Value>, field: &Field, constraints: &Constraints) {
    let integer = constraints.integer || field.props.get("step") == Some(&json!(1));
    schema.insert("type".into(), if integer { "integer" } else { "number" }.into());
    constraints.apply_to_number(schema);
    for (prop, key) in [("min", "minimum"), ("max", "maximum")] {
        if let Some(value) = field.props.get(prop).filter(|value| value.is_number()) {
            schema.entry(key).or_insert_with(|| value.clone());
        }
    }
}

fn nullable(schema: &mut Map<String, Value>) {
    match schema.get("type").cloned() {
        Some(Value::String(kind)) => {
            schema.insert("type".into(), json!([kind, "null"]));
        }
        Some(Value::Array(mut kinds)) => {
            kinds.push("null".into());
            schema.insert("type".into(), Value::Array(kinds));
        }
        _ => {}
    }
}

fn static_options(field: &Field) -> Option<Vec<Value>> {
    let options = field.props.get("options")?.as_array()?;
    if options.is_empty() && field.traits().computed_options {
        return None;
    }
    Some(
        options
            .iter()
            .filter_map(|option| option.get("value").cloned())
            .collect(),
    )
}

fn enum_schema(values: &[Value]) -> Value {
    let kind = if values.iter().all(Value::is_i64) && !values.is_empty() {
        "integer"
    } else if values.iter().all(Value::is_number) && !values.is_empty() {
        "number"
    } else if values.iter().all(Value::is_boolean) && !values.is_empty() {
        "boolean"
    } else {
        "string"
    };
    if values.is_empty() {
        json!({ "type": kind })
    } else {
        json!({ "type": kind, "enum": values })
    }
}

fn describe(field: &Field, constraints: &Constraints, related: Option<&str>, computed: bool) -> Option<String> {
    let mut parts = vec![field.label.clone()];
    if let Some(help) = &field.helper_text {
        parts.push(help.clone());
    }
    if let Some(table) = related {
        parts.push(format!(
            "The key of a record in `{table}`; find keys with list_records on the resource that manages it."
        ));
    }
    if computed {
        parts.push("The allowed values depend on other fields.".into());
    }
    if let Some(options) = field.props.get("options").and_then(Value::as_array) {
        let labelled: Vec<String> = options
            .iter()
            .filter_map(|option| {
                Some(format!(
                    "{} = {}",
                    text(option.get("value")?),
                    text(option.get("label")?)
                ))
            })
            .collect();
        if !labelled.is_empty() && related.is_none() {
            parts.push(format!("Options: {}.", labelled.join(", ")));
        }
    }
    if field.visible_when.is_some() {
        parts.push("Only used while its visibility condition holds; otherwise the value is ignored.".into());
    }
    if field.disabled_when.is_some() {
        parts.push("Cannot be written while its disabled condition holds.".into());
    }
    if field.required_when.is_some() {
        parts.push("Required while its required condition holds.".into());
    }
    parts.extend(constraints.notes.iter().cloned());
    (parts.len() > 1 || !field.label.is_empty()).then(|| parts.join(" "))
}
