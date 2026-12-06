use std::future::Future;
use std::sync::Arc;

use laravel::axum::http::Method;
use laravel::axum::http::StatusCode;
use laravel::axum::http::request::Parts;
use laravel::http::{IntoResponse, Json, Response};
use serde_json::json;

use super::conversation::Owner;
use super::tools::Toolbox;
use crate::mcp::{Grant, Maker};
use crate::panel::Panel;
use crate::tenancy;

pub(crate) struct Refusal {
    status: u16,
    code: &'static str,
    message: String,
}

impl Refusal {
    pub(crate) fn new(status: u16, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::BAD_GATEWAY);
        (status, Json(json!({ "message": self.message, "code": self.code }))).into_response()
    }
}

pub(crate) enum Halt {
    Refused(Refusal),
    Failed(laravel::Error),
}

impl From<Refusal> for Halt {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<laravel::Error> for Halt {
    fn from(error: laravel::Error) -> Self {
        Self::Failed(error)
    }
}

impl From<serde_json::Error> for Halt {
    fn from(error: serde_json::Error) -> Self {
        Self::Failed(error.into())
    }
}

pub(crate) async fn settle(run: impl Future<Output = Result<Response, Halt>>) -> laravel::Result<Response> {
    match run.await {
        Ok(response) => Ok(response),
        Err(Halt::Refused(refusal)) => Ok(refusal.into_response()),
        Err(Halt::Failed(error)) => Err(error),
    }
}

pub(crate) struct Access {
    pub maker: Maker,
    pub owner: Owner,
    pub grant: Grant,
    pub toolbox: Toolbox,
}

pub(crate) async fn authorize(panel: &Arc<Panel>, parts: Parts, tenant: Option<String>) -> Result<Access, Halt> {
    let maker = Maker::new(parts, Arc::clone(panel), tenant.clone());
    let made = maker
        .fork()
        .make(Method::GET, "", None, tenant.as_deref(), false)
        .await?;
    let request = Arc::new(made.request);
    let user = panel.current_user(&request).await?;
    let Some((user, id)) = user.and_then(|user| user.id.clone().map(|id| (user, id))) else {
        return Err(Refusal::new(403, "forbidden", "You are not allowed to use the assistant.").into());
    };
    if let Some(gate) = panel.ai.gate()
        && !gate(user, Arc::clone(&request)).await?
    {
        return Err(Refusal::new(403, "forbidden", "You are not allowed to use the assistant.").into());
    }
    let toolbox = Toolbox::new(panel, id.clone());
    Ok(Access {
        maker: maker.pinned(tenancy::active_slug()),
        owner: Owner {
            panel: panel.panel_id().to_owned(),
            user_id: id,
            tenant: tenancy::active_key(),
        },
        grant: toolbox.grant().clone(),
        toolbox,
    })
}
