mod config;
mod custom;
mod grant;
mod ops;
mod protocol;
mod rules;
mod schema;
mod server;
mod tools;

use std::marker::PhantomData;
use std::sync::Arc;

use laravel::auth::{Authenticatable, Authenticate, RequestGuard};
use laravel::http::{Middleware, Next, Request, Response};
use laravel::model::Model;

pub use config::{Mcp, Operation};
pub use custom::{McpContext, McpTool, ToolSchema};
pub(crate) use grant::{Assistant, Grant};
pub(crate) use ops::Operations;
pub(crate) use server::Maker;
pub(crate) use tools::{Effect, Outcome, effect, invoke, offered_tools, subject};

use crate::access::tokens::{self, AccessToken};
use crate::panel::Panel;

pub(crate) trait Owners: Send + Sync {
    fn register(&self, app: &mut laravel::container::Registrar);
    fn routes(&self, route: &mut laravel::prelude::Router, panel: &Arc<Panel>);
}

struct Of<U>(PhantomData<fn() -> U>);

impl<U: Model + Authenticatable> Owners for Of<U> {
    fn register(&self, app: &mut laravel::container::Registrar) {
        app.instance(McpGuard::<U>(PhantomData));
    }

    fn routes(&self, route: &mut laravel::prelude::Router, panel: &Arc<Panel>) {
        server::routes::<U>(route, panel);
    }
}

pub(crate) struct McpGuard<U>(PhantomData<fn() -> U>);

impl<U: Model + Authenticatable> RequestGuard for McpGuard<U> {
    type User = U;

    async fn user(&self, request: &Request) -> laravel::Result<Option<U>> {
        match request.extension::<AccessToken>() {
            Some(token) => tokens::owner::<U>(token).await,
            None => Ok(None),
        }
    }
}

pub(crate) struct McpAuth<U> {
    panel: String,
    user: PhantomData<fn() -> U>,
}

impl<U> McpAuth<U> {
    pub(crate) fn new(panel: &str) -> Self {
        Self {
            panel: panel.to_owned(),
            user: PhantomData,
        }
    }
}

impl<U: Model + Authenticatable> Middleware for McpAuth<U> {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        let Some(token) = tokens::authenticate_for(&self.panel, &request).await? else {
            return Ok(server::unauthorized(
                "A valid access token is required. Send `Authorization: Bearer <token>`.",
            ));
        };
        request.extensions_mut().insert(token);
        match Authenticate::via::<McpGuard<U>>().handle(request, next).await {
            Err(error) if error.status().as_u16() == 401 => {
                Ok(server::unauthorized("The token's user can no longer be found."))
            }
            other => other,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Config {
    enabled: bool,
    owners: Option<Arc<dyn Owners>>,
    tools: Vec<McpTool>,
}

impl Config {
    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn register(&self, app: &mut laravel::container::Registrar) {
        if let Some(owners) = &self.owners {
            owners.register(app);
        }
    }

    pub(crate) fn routes(&self, route: &mut laravel::prelude::Router, panel: &Arc<Panel>) {
        let owners = self.owners.as_ref().expect("`Panel::mcp` needs to know the user model that owns access tokens: use `Panel::login::<User>()` or `Panel::mcp_user::<User>()`");
        owners.routes(route, panel);
    }

    pub(crate) fn default_owners<U: Model + Authenticatable>(&mut self) {
        self.owners.get_or_insert_with(|| Arc::new(Of::<U>(PhantomData)));
    }

    pub(crate) fn tools(&self) -> &[McpTool] {
        &self.tools
    }
}

impl Panel {
    #[must_use]
    pub fn mcp(mut self) -> Self {
        self.mcp.enabled = true;
        self
    }

    #[must_use]
    pub fn mcp_user<U: Model + Authenticatable>(mut self) -> Self {
        self.mcp.enabled = true;
        self.mcp.owners = Some(Arc::new(Of::<U>(PhantomData)));
        self
    }

    #[must_use]
    pub fn mcp_tool(mut self, tool: McpTool) -> Self {
        self.mcp.enabled = true;
        self.mcp.tools.push(tool);
        self
    }
}
