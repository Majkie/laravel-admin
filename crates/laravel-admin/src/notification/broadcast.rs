use std::sync::Arc;

use laravel::broadcast::{self, Channels};
use laravel::config::broadcasting::ConnectionConfig;
use laravel::http::Request;
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::panel::Panel;
use crate::tenancy;

const PREFIX: &str = "laravel-admin.notifications";

pub(crate) const CREATED: &str = "notification.created";
pub(crate) const BROADCAST: &str = "notification.broadcast";
pub(crate) const READ: &str = "notification.read";
pub(crate) const DELETED: &str = "notification.deleted";

#[derive(Deserialize)]
struct ChannelParams {
    user: String,
    #[serde(default)]
    tenant: Option<String>,
}

fn prefix(panel: &str) -> String {
    if panel == crate::access::tokens::DEFAULT_PANEL {
        PREFIX.to_owned()
    } else {
        format!("laravel-admin.panel.{}.notifications", escape(panel))
    }
}

pub(crate) fn channel(panel: &str, user: &str, tenant: Option<&str>) -> String {
    let prefix = prefix(panel);
    match tenant {
        Some(tenant) => format!("{prefix}.{}.{}", escape(tenant), escape(user)),
        None => format!("{prefix}.{}", escape(user)),
    }
}

pub(crate) fn active_channel(panel: &Panel, user: &str) -> Option<String> {
    if !panel.broadcasts_notifications() {
        return None;
    }
    if panel.tenancy().is_none() {
        return Some(channel(panel.panel_id(), user, None));
    }
    tenancy::active_slug().map(|slug| channel(panel.panel_id(), user, Some(&slug)))
}

pub(crate) async fn publish(channel: &str, event: &str, payload: Value) -> laravel::Result<()> {
    broadcast::private(channel).send(event, payload).await
}

pub(crate) fn connected() -> bool {
    let config = laravel::config();
    matches!(
        config.broadcasting.connections.get(&config.broadcasting.default),
        Some(ConnectionConfig::Reverb(_))
    )
}

pub(crate) fn connection(panel: &Panel) -> Option<Value> {
    let config = laravel::config();
    match config.broadcasting.connections.get(&config.broadcasting.default)? {
        ConnectionConfig::Reverb(reverb) => Some(json!({
            "key": reverb.key,
            "endpoint": reverb.endpoint,
            "authEndpoint": format!("{}/broadcasting/auth", panel.base()),
        })),
        _ => None,
    }
}

pub(crate) fn client(panel: &Panel, user: &str) -> Option<Value> {
    let channel = active_channel(panel, user)?;
    let mut client = connection(panel)?;
    client["channel"] = channel.into();
    Some(client)
}

pub(crate) fn register(channels: &mut Channels, panel: &Arc<Panel>) {
    let prefix = prefix(panel.panel_id());
    let pattern = if panel.tenancy().is_some() {
        format!("{prefix}.{{tenant}}.{{user}}")
    } else {
        format!("{prefix}.{{user}}")
    };
    let panel = Arc::clone(panel);
    channels.private(
        &pattern,
        move |Params(params): Params<ChannelParams>, request: Request| {
            let panel = Arc::clone(&panel);
            async move { authorize(&panel, params, request).await }
        },
    );
}

async fn authorize(panel: &Panel, params: ChannelParams, request: Request) -> laravel::Result<bool> {
    let request = match params.tenant.as_deref().map(unescape) {
        Some(Some(slug)) => match panel.enter(Some(&slug), request).await {
            Ok(request) => request,
            Err(_) => return Ok(false),
        },
        Some(None) => return Ok(false),
        None => request,
    };
    let user = panel.current_user(&Arc::new(request)).await?;
    Ok(user
        .and_then(|user| user.id)
        .is_some_and(|id| escape(&id) == params.user))
}

pub(crate) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' {
            escaped.push(char::from(byte));
        } else {
            escaped.push_str(&format!("={byte:02X}"));
        }
    }
    escaped
}

pub(crate) fn unescape(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'=' {
            let hex = text.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}
