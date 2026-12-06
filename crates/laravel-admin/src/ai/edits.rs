use std::sync::Arc;

use serde_json::{Map, Value, json};

use super::ToolDefinition;
use crate::form::choice::text;
use crate::mcp::{Grant, Maker, Outcome, invoke};
use crate::panel::Panel;

pub(crate) const SUGGEST_EDITS: &str = "suggest_edits";

const SUGGEST_DESCRIPTION: &str = "Proposes values for the form the user has open, either a record's edit form (pass `key`) or a resource's create form (omit `key`). Nothing is saved: the interface shows the user a review card, and they apply the values to their unsaved draft and save through the form. Use it instead of update_record or create_record when the user is working in a form or asks for help filling in or rewording one. Send only the fields you want to change, by field name as in describe_resource.";

const SUGGESTED: &str =
    "Shown to the user as a suggestion on their form. Nothing is saved until they apply it and save the form.";

pub(crate) fn definition(describe_resource: &Value) -> ToolDefinition {
    ToolDefinition {
        name: SUGGEST_EDITS.to_owned(),
        description: SUGGEST_DESCRIPTION.to_owned(),
        schema: json!({
            "type": "object",
            "properties": {
                "resource": describe_resource["properties"]["resource"].clone(),
                "key": { "type": ["string", "integer"], "description": "The key of the record whose edit form is open. Omit for the create form." },
                "changes": { "type": "object", "description": "The new values by form field name.", "minProperties": 1 },
                "note": { "type": "string", "description": "One short sentence on what was changed and why." },
            },
            "required": ["resource", "changes"],
            "additionalProperties": false,
        }),
    }
}

fn failure(code: &str, message: impl Into<String>) -> (Outcome, Option<Value>) {
    let value = json!({ "error": code, "message": message.into() });
    (Outcome { value, is_error: true }, None)
}

fn optional_key(input: &Map<String, Value>) -> Option<String> {
    input
        .get("key")
        .filter(|key| matches!(key, Value::String(_) | Value::Number(_)))
        .map(text)
        .filter(|key| !key.is_empty())
}

pub(crate) async fn suggest(
    panel: &Arc<Panel>,
    grant: &Grant,
    maker: Maker,
    input: Map<String, Value>,
) -> (Outcome, Option<Value>) {
    let Some(changes) = input
        .get("changes")
        .and_then(Value::as_object)
        .filter(|changes| !changes.is_empty())
    else {
        return failure(
            "invalid_arguments",
            "`changes` is required: an object of form field names and their new values.",
        );
    };
    let resource = input.get("resource").cloned().unwrap_or(Value::Null);
    let described = invoke(
        panel,
        grant,
        maker.fork(),
        "describe_resource",
        Map::from_iter([("resource".to_owned(), resource.clone())]),
    )
    .await;
    if described.is_error {
        return (described, None);
    }
    let key = optional_key(&input);
    let record = match &key {
        Some(key) => {
            let arguments = Map::from_iter([("resource".to_owned(), resource), ("key".to_owned(), json!(key))]);
            let loaded = invoke(panel, grant, maker, "get_record", arguments).await;
            if loaded.is_error {
                return (loaded, None);
            }
            if loaded.value["canUpdate"] != true {
                return failure("forbidden", "The user is not allowed to update this record.");
            }
            Some(loaded.value)
        }
        None => {
            if described.value["permissions"]["create"] != true {
                return failure(
                    "forbidden",
                    "The user is not allowed to create records of this resource.",
                );
            }
            None
        }
    };
    let fields: Vec<&Value> = described.value["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|field| field["writable"] == true)
        .collect();
    let unknown: Vec<&str> = changes
        .keys()
        .map(String::as_str)
        .filter(|name| !fields.iter().any(|field| field["name"] == *name))
        .collect();
    if !unknown.is_empty() {
        let valid: Vec<&str> = fields.iter().filter_map(|field| field["name"].as_str()).collect();
        return failure(
            "unknown_fields",
            format!(
                "The form has no writable field named {}. Valid fields: {}.",
                unknown.join(", "),
                valid.join(", ")
            ),
        );
    }
    let edits: Vec<Value> = fields
        .iter()
        .filter_map(|field| {
            let value = changes.get(field["name"].as_str()?)?;
            Some(json!({
                "name": field["name"],
                "label": field["label"],
                "value": value,
                "display": display(field, value),
            }))
        })
        .collect();
    let names: Vec<&Value> = edits.iter().map(|edit| &edit["name"]).collect();
    let slug = text(&described.value["resource"]);
    let prefix = panel.prefix();
    let url = match &record {
        Some(record) => format!("{prefix}/{slug}/{}/edit", text(&record["key"])),
        None => format!("{prefix}/{slug}/create"),
    };
    let view = json!({
        "kind": "edits",
        "resource": slug,
        "resourceLabel": described.value["label"],
        "key": record.as_ref().map(|record| text(&record["key"])),
        "title": record.as_ref().map(|record| record["title"].clone()),
        "url": url,
        "note": input.get("note").map(text).filter(|note| !note.is_empty()),
        "changes": edits,
    });
    let outcome = Outcome {
        value: json!({ "suggested": true, "fields": names, "message": SUGGESTED }),
        is_error: false,
    };
    (outcome, Some(view))
}

fn display(field: &Value, value: &Value) -> String {
    match value {
        Value::Array(items) => items
            .iter()
            .map(|item| display(field, item))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(_) => value.to_string(),
        _ => option_label(field, value).unwrap_or_else(|| text(value)),
    }
}

fn option_label(field: &Value, value: &Value) -> Option<String> {
    let schema = &field["schema"];
    let allowed = schema["enum"]
        .as_array()
        .or_else(|| schema["items"]["enum"].as_array())?;
    let options = schema["description"].as_str()?.split_once("Options: ")?.1;
    let position = allowed.iter().position(|candidate| candidate == value)?;
    let marker = format!("{} = ", text(value));
    let label = &options[options.find(&marker)? + marker.len()..];
    let end = allowed
        .get(position + 1)
        .and_then(|next| label.find(&format!(", {} = ", text(next))))
        .or_else(|| label.find(". "))
        .unwrap_or(label.len());
    Some(label[..end].trim_end_matches('.').to_owned())
}
