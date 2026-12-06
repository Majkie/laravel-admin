use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

const LENGTH: usize = 16;

pub(crate) fn of(record: &Map<String, Value>, relations: &Map<String, Value>) -> String {
    let canonical = canonical(&Value::Array(vec![
        Value::Object(record.clone()),
        Value::Object(
            relations
                .iter()
                .map(|(name, value)| (name.clone(), ordered(value)))
                .collect(),
        ),
    ]));
    let mut token = hex::encode(Sha256::digest(canonical.as_bytes()));
    token.truncate(LENGTH);
    token
}

fn ordered(value: &Value) -> Value {
    match value {
        Value::Array(items) => {
            let mut items: Vec<(String, &Value)> = items.iter().map(|item| (canonical(item), item)).collect();
            items.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Array(items.into_iter().map(|(_, item)| item.clone()).collect())
        }
        other => other.clone(),
    }
}

fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            let body: Vec<String> = entries
                .into_iter()
                .map(|(name, value)| format!("{}:{}", Value::String(name.clone()), canonical(value)))
                .collect();
            format!("{{{}}}", body.join(","))
        }
        Value::Array(items) => format!("[{}]", items.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn map(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn token_is_short_and_stable() {
        let token = of(&map(json!({ "id": 1, "title": "A" })), &map(json!({ "tags": [1, 2] })));
        assert_eq!(token.len(), 16);
        assert_eq!(
            token,
            of(&map(json!({ "id": 1, "title": "A" })), &map(json!({ "tags": [1, 2] })))
        );
    }

    #[test]
    fn key_and_relation_order_do_not_matter() {
        let one = of(
            &map(json!({ "a": 1, "b": { "x": 1, "y": 2 } })),
            &map(json!({ "tags": [1, 2, 3] })),
        );
        let two = of(
            &map(json!({ "b": { "y": 2, "x": 1 }, "a": 1 })),
            &map(json!({ "tags": [3, 1, 2] })),
        );
        assert_eq!(one, two);
    }

    #[test]
    fn changes_change_the_token() {
        let base = of(&map(json!({ "title": "A" })), &map(json!({ "tags": [1] })));
        assert_ne!(base, of(&map(json!({ "title": "B" })), &map(json!({ "tags": [1] }))));
        assert_ne!(base, of(&map(json!({ "title": "A" })), &map(json!({ "tags": [1, 2] }))));
    }
}
