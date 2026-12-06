use std::sync::Arc;

use laravel::axum::extract::Request;
use laravel::axum::http::StatusCode;
use laravel::http::{IntoResponse, Json, Response};
use serde_json::json;

use super::Params;
use super::access::{Refusal, authorize, settle};
use super::conversation::Chat;
use crate::panel::Panel;

fn unknown() -> Refusal {
    Refusal::new(404, "not_found", "That conversation does not exist.")
}

pub(crate) async fn index(panel: Arc<Panel>, params: Params, request: Request) -> laravel::Result<Response> {
    settle(async {
        let access = authorize(&panel, request.into_parts().0, params.tenant).await?;
        let conversations = access.owner.recent().await?;
        Ok(Json(json!({ "conversations": conversations })).into_response())
    })
    .await
}

pub(crate) async fn show(panel: Arc<Panel>, params: Params, request: Request) -> laravel::Result<Response> {
    settle(async {
        let access = authorize(&panel, request.into_parts().0, params.tenant).await?;
        let id = params.id.unwrap_or_default();
        let resolved = panel.ai.resolve().ok();
        let (provider, model) = resolved.map_or(("", ""), |resolved| {
            let model = resolved.default_model();
            (model.provider.id(), model.model.as_str())
        });
        let chat = Chat::find(access.owner.clone(), &id, provider, model)
            .await?
            .ok_or_else(unknown)?;
        Ok(Json(chat.view(&access.toolbox)).into_response())
    })
    .await
}

pub(crate) async fn destroy(panel: Arc<Panel>, params: Params, request: Request) -> laravel::Result<Response> {
    settle(async {
        let access = authorize(&panel, request.into_parts().0, params.tenant).await?;
        if !access.owner.forget(&params.id.unwrap_or_default()).await? {
            return Err(unknown().into());
        }
        Ok(StatusCode::NO_CONTENT.into_response())
    })
    .await
}
