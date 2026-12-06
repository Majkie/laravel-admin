use std::time::{Duration, SystemTime, UNIX_EPOCH};

use laravel::http::Request;
use laravel::storage;
use serde::{Deserialize, Serialize};

use crate::panel::Panel;
use crate::tenancy;

pub(crate) const ROUTE: &str = "-/downloads";
pub(crate) const DISK: &str = "local";
pub(crate) const DIRECTORY: &str = "admin-downloads";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Ticket {
    #[serde(default = "crate::panel::registry::default_id")]
    panel: String,
    path: String,
    name: String,
    content_type: String,
    user: Option<String>,
    tenant: Option<String>,
    expires: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub(crate) fn private_path(extension: &str) -> String {
    format!("{DIRECTORY}/{}.{extension}", laravel::str::random(40))
}

pub(crate) fn content_type(extension: &str) -> &'static str {
    match extension {
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "text/csv; charset=utf-8",
    }
}

pub(crate) fn link(
    panel: &Panel,
    path: &str,
    name: &str,
    user: Option<String>,
    lifetime: Duration,
) -> laravel::Result<String> {
    let extension = path.rsplit('.').next().unwrap_or("csv");
    let ticket = Ticket {
        panel: panel.panel_id().to_owned(),
        path: path.to_owned(),
        name: name.to_owned(),
        content_type: content_type(extension).to_owned(),
        user,
        tenant: tenancy::active_key(),
        expires: now() + lifetime.as_secs(),
    };
    let token = laravel::crypt::encrypt(&ticket)?;
    let token: String = form_urlencoded::byte_serialize(token.as_bytes()).collect();
    Ok(format!("{}/{ROUTE}?token={token}", panel.prefix()))
}

pub(crate) async fn serve(panel: &Panel, request: Request) -> laravel::Result<storage::FileResponse> {
    let token = request
        .uri()
        .query()
        .and_then(|query| {
            form_urlencoded::parse(query.as_bytes())
                .find(|(name, _)| name == "token")
                .map(|(_, token)| token.into_owned())
        })
        .ok_or_else(|| laravel::abort(404))?;
    let ticket: Ticket = laravel::crypt::decrypt(&token).map_err(|_| laravel::abort(403))?;
    if ticket.panel != panel.panel_id() {
        return Err(laravel::abort(404));
    }
    if now() > ticket.expires {
        return Err(laravel::abort(403));
    }
    if ticket.tenant != tenancy::active_key() {
        return Err(laravel::abort(403));
    }
    let request = std::sync::Arc::new(request);
    let user = panel.current_user(&request).await?.and_then(|user| user.id);
    if ticket.user != user {
        return Err(laravel::abort(403));
    }
    if !ticket.path.starts_with(&format!("{DIRECTORY}/")) || ticket.path.contains("..") {
        return Err(laravel::abort(403));
    }
    Ok(storage::disk(DISK)?
        .download(&ticket.path)?
        .name(ticket.name)
        .content_type(ticket.content_type))
}
