use std::sync::Arc;

use laravel::auth::Authenticatable;
use laravel::axum::body::{Body, to_bytes};
use laravel::axum::extract::OriginalUri;
use laravel::axum::http::request::Parts;
use laravel::axum::http::{self, HeaderValue, Method, StatusCode, Uri, header};
use laravel::http::{IntoResponse, Json, Request, Response};
use laravel::model::Model;
use laravel::prelude::{Params, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::McpAuth;
use super::grant::Grant;
use super::protocol::{self, Message, RpcError};
use super::tools;
use crate::access::tokens::AccessToken;
use crate::panel::Panel;

const MAX_BODY: usize = 1024 * 1024;

#[derive(Deserialize)]
struct TenantParams {
    tenant: String,
}

pub(crate) fn routes<U: Model + Authenticatable>(route: &mut Router, panel: &Arc<Panel>) {
    let base = panel.base().to_owned();
    mount::<U>(route, panel, format!("{base}/mcp"));
    if panel.tenancy().is_some() && !panel.tenants_by_domain() {
        let panel = Arc::clone(panel);
        let post_panel = Arc::clone(&panel);
        let pattern = format!("{base}/{{tenant}}/mcp");
        let auth = McpAuth::<U>::new(panel.panel_id());
        route
            .post(
                &pattern,
                move |Params(params): Params<TenantParams>, request: laravel::axum::extract::Request| {
                    let panel = Arc::clone(&post_panel);
                    async move { serve(panel, Some(params.tenant), request).await }
                },
            )
            .middleware(auth);
        route.get(&pattern, async || not_allowed());
    }
}

fn mount<U: Model + Authenticatable>(route: &mut Router, panel: &Arc<Panel>, pattern: String) {
    let auth = McpAuth::<U>::new(panel.panel_id());
    let panel = Arc::clone(panel);
    route
        .post(&pattern, move |request: laravel::axum::extract::Request| {
            let panel = Arc::clone(&panel);
            async move { serve(panel, None, request).await }
        })
        .middleware(auth);
    route.get(&pattern, async || not_allowed());
}

fn not_allowed() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        Json(json!({ "error": "This MCP endpoint takes JSON-RPC requests by POST; it has no event stream." })),
    )
        .with_header("allow", "POST")
}

pub(crate) fn unauthorized(message: &str) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32001, "message": message } })),
    )
        .with_header("www-authenticate", "Bearer realm=\"mcp\", error=\"invalid_token\"")
}

fn rpc(status: StatusCode, body: &Value) -> Response {
    (status, Json(body.clone())).with_header(header::CACHE_CONTROL, "no-store")
}

async fn serve(
    panel: Arc<Panel>,
    path_tenant: Option<String>,
    request: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, body) = request.into_parts();
    let Some(token) = parts.extensions.get::<AccessToken>().cloned() else {
        return Ok(unauthorized(
            "A valid access token is required. Send `Authorization: Bearer <token>`.",
        ));
    };
    if let Some(version) = parts
        .headers
        .get("mcp-protocol-version")
        .and_then(|value| value.to_str().ok())
        && !protocol::VERSIONS.contains(&version)
    {
        let error = RpcError::new(
            protocol::INVALID_REQUEST,
            format!("Unsupported MCP-Protocol-Version `{version}`."),
        )
        .with_data(json!({ "supported": protocol::VERSIONS }));
        return Ok(rpc(StatusCode::BAD_REQUEST, &protocol::failure(&Value::Null, &error)));
    }
    let bytes = match to_bytes(body, MAX_BODY).await {
        Ok(bytes) => bytes,
        Err(_) => {
            let error = RpcError::new(
                protocol::INVALID_REQUEST,
                "The request body is too large or unreadable.",
            );
            return Ok(rpc(StatusCode::BAD_REQUEST, &protocol::failure(&Value::Null, &error)));
        }
    };
    let (id, method, params) = match protocol::parse(&bytes) {
        Ok(Message::Request { id, method, params }) => (id, method, params),
        Ok(Message::Notification) => return Ok(StatusCode::ACCEPTED.into_response()),
        Err(error) => {
            let status = StatusCode::BAD_REQUEST;
            return Ok(rpc(status, &protocol::failure(&Value::Null, &error)));
        }
    };
    let maker = Maker::new(parts, Arc::clone(&panel), path_tenant);
    let reply = match tools::dispatch(&panel, &Grant::Token(token), maker, &method, params).await {
        Ok(result) => protocol::success(&id, result),
        Err(error) => protocol::failure(&id, &error),
    };
    Ok(rpc(StatusCode::OK, &reply))
}

pub(crate) struct Maker {
    parts: Parts,
    panel: Arc<Panel>,
    path_tenant: Option<String>,
}

pub(crate) struct Made {
    pub request: Request,
    pub actor: Option<String>,
}

impl Maker {
    pub(crate) fn new(parts: Parts, panel: Arc<Panel>, path_tenant: Option<String>) -> Self {
        Self {
            parts,
            panel,
            path_tenant,
        }
    }

    pub(crate) fn fork(&self) -> Self {
        let (mut parts, ()) = http::Request::new(()).into_parts();
        parts.method = self.parts.method.clone();
        parts.uri = self.parts.uri.clone();
        parts.version = self.parts.version;
        parts.headers = self.parts.headers.clone();
        parts.extensions = self.parts.extensions.clone();
        Self::new(parts, Arc::clone(&self.panel), self.path_tenant.clone())
    }

    pub(crate) fn pinned(mut self, tenant: Option<String>) -> Self {
        self.path_tenant = tenant.or(self.path_tenant);
        self
    }

    pub fn path_tenant(&self) -> Option<&str> {
        self.path_tenant.as_deref()
    }

    pub async fn make(
        self,
        method: Method,
        query: &str,
        body: Option<&Value>,
        tenant: Option<&str>,
        wants_actor: bool,
    ) -> laravel::Result<Made> {
        let Self { mut parts, panel, .. } = self;
        parts.method = method;
        let path = parts.uri.path().to_owned();
        let target = if query.is_empty() {
            path
        } else {
            format!("{path}?{query}")
        };
        let uri = target.parse::<Uri>().map_err(|_| laravel::abort(400))?;
        parts.extensions.insert(OriginalUri(uri.clone()));
        parts.uri = uri;
        parts.headers.remove(header::CONTENT_LENGTH);
        let payload = match body {
            Some(body) => {
                parts
                    .headers
                    .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
                Body::from(serde_json::to_vec(body)?)
            }
            None => Body::empty(),
        };
        laravel::context::add_hidden(crate::notification::WITHOUT_INERTIA, true);
        crate::i18n::timezone::begin(panel.zone_name());
        let mut request = Request::from_http(http::Request::from_parts(parts, payload));
        request.load_input().await?;
        panel.attach_user(&mut request);
        let mut request = panel.enter(tenant, request).await?;
        let mut actor = None;
        if wants_actor {
            let shared = Arc::new(request);
            actor = panel.current_user(&shared).await?.map(|user| user.name);
            request = Arc::try_unwrap(shared).map_err(|_| laravel::abort(500))?;
        }
        Ok(Made { request, actor })
    }
}
