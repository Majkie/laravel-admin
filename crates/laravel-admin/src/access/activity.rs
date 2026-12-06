use laravel::context;
use laravel::model::{create, model};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::access::tokens::AccessToken;
use crate::form::choice::text;

const ACTOR: &str = "laravel_admin.activity_actor";

const SENSITIVE: [&str; 4] = ["password", "secret", "token", "hash"];

#[model(table = "admin_activity")]
pub struct ActivityEntry {
    pub id: i64,
    pub actor_id: Option<String>,
    pub actor_name: Option<String>,
    pub token_id: Option<i64>,
    pub token_name: Option<String>,
    pub source: String,
    pub resource: String,
    pub record_key: Option<String>,
    pub operation: String,
    pub payload: Value,
    pub tenant: Option<String>,
    pub panel: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Ui,
    Mcp,
    Ai,
}

impl Source {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ui => "ui",
            Self::Mcp => "mcp",
            Self::Ai => "ai",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Actor {
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct NewActivity {
    source: Source,
    actor_id: Option<String>,
    actor_name: Option<String>,
    token_id: Option<i64>,
    token_name: Option<String>,
    resource: String,
    record_key: Option<String>,
    operation: String,
    payload: Value,
    tenant: Option<String>,
    panel: Option<String>,
}

impl NewActivity {
    #[must_use]
    pub fn ui(resource: impl Into<String>, operation: impl Into<String>) -> Self {
        Self::new(Source::Ui, resource, operation)
    }

    #[must_use]
    pub fn mcp(token: &AccessToken, resource: impl Into<String>, operation: impl Into<String>) -> Self {
        let mut activity = Self::new(Source::Mcp, resource, operation);
        activity.actor_id = Some(token.user_id.clone());
        activity.token_id = Some(token.id);
        activity.token_name = Some(token.name.clone());
        activity.panel = Some(token.panel.clone());
        activity
    }

    #[must_use]
    pub fn ai(
        panel: impl Into<String>,
        user_id: Option<String>,
        resource: impl Into<String>,
        operation: impl Into<String>,
    ) -> Self {
        let mut activity = Self::new(Source::Ai, resource, operation);
        activity.actor_id = user_id;
        activity.panel = Some(panel.into());
        activity
    }

    #[must_use]
    pub fn new(source: Source, resource: impl Into<String>, operation: impl Into<String>) -> Self {
        Self {
            source,
            actor_id: None,
            actor_name: None,
            token_id: None,
            token_name: None,
            resource: resource.into(),
            record_key: None,
            operation: operation.into(),
            payload: Value::Object(Map::new()),
            tenant: None,
            panel: None,
        }
    }

    #[must_use]
    pub fn actor(mut self, id: impl ToString) -> Self {
        self.actor_id = Some(id.to_string());
        self
    }

    #[must_use]
    pub fn actor_name(mut self, name: impl Into<String>) -> Self {
        self.actor_name = Some(name.into());
        self
    }

    #[must_use]
    pub fn key(mut self, key: impl ToString) -> Self {
        self.record_key = Some(key.to_string());
        self
    }

    #[must_use]
    pub fn tenant(mut self, key: impl ToString) -> Self {
        self.tenant = Some(key.to_string());
        self
    }

    #[must_use]
    pub fn payload(mut self, payload: Value) -> Self {
        self.payload = payload;
        self
    }

    pub async fn record(self) -> laravel::Result<ActivityEntry> {
        record(self).await
    }
}

pub async fn record(activity: NewActivity) -> laravel::Result<ActivityEntry> {
    create!(ActivityEntry {
        actor_id: activity.actor_id,
        actor_name: activity.actor_name,
        token_id: activity.token_id,
        token_name: activity.token_name,
        source: activity.source.as_str().to_owned(),
        resource: activity.resource,
        record_key: activity.record_key,
        operation: activity.operation,
        payload: redact(activity.payload),
        tenant: activity.tenant.or_else(crate::tenancy::active_key),
        panel: activity.panel.unwrap_or_else(crate::uploads::current_panel),
    })
    .await
}

pub(crate) fn set_actor(actor: &Actor) {
    context::add_hidden(ACTOR, actor);
}

pub(crate) async fn record_ui(
    resource: &str,
    key: Option<String>,
    operation: &str,
    payload: Value,
) -> laravel::Result<()> {
    let mut activity = NewActivity::ui(resource, operation).payload(payload);
    activity.record_key = key;
    if let Some(actor) = context::get_hidden::<Actor>(ACTOR) {
        activity.actor_id = actor.id;
        activity.actor_name = Some(actor.name);
    }
    record(activity).await.map(drop)
}

pub(crate) fn changes(before: &Map<String, Value>, after: &Map<String, Value>) -> Value {
    let changed: Map<String, Value> = after
        .iter()
        .filter(|(name, value)| before.get(*name) != Some(*value) && !matches!(name.as_str(), "updated_at"))
        .map(|(name, value)| {
            let from = before.get(name).cloned().unwrap_or(Value::Null);
            (name.clone(), serde_json::json!({ "from": from, "to": value }))
        })
        .collect();
    serde_json::json!({ "changes": changed })
}

pub(crate) fn action_entry(name: &str, input: Map<String, Value>) -> (String, Option<String>, Value) {
    let key = match (input.get("key"), input.get("keys")) {
        (Some(key), _) if !key.is_null() => Some(text(key)),
        (_, Some(Value::Array(keys))) if keys.len() == 1 => keys.first().map(text),
        _ => None,
    };
    let operation = match name {
        _ if name.starts_with("column:") => "update",
        _ if name.starts_with("detach") => "detach",
        _ => name,
    };
    let mut payload = input;
    if let Some(column) = name.strip_prefix("column:") {
        payload.insert("column".into(), column.into());
    }
    (operation.to_owned(), key, Value::Object(payload))
}

fn redact(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(name, value)| {
                    let lowered = name.to_lowercase();
                    if SENSITIVE.iter().any(|word| lowered.contains(word)) {
                        (name, Value::String("[redacted]".into()))
                    } else {
                        (name, redact(value))
                    }
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(redact).collect()),
        other => other,
    }
}
