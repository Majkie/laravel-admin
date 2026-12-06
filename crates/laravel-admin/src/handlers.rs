use std::sync::Arc;

use laravel::inertia::Page;
use laravel::prelude::*;
use serde::Deserialize;

use crate::form::LiveResponse;
use crate::form::choice::OptionsPage;
use crate::page::ErasedPage;
use crate::panel::Panel;
use crate::resource::relation::RelationAction;
use crate::resource::{ErasedResource, Nest};

/// Every parameter a panel route can have. A nested resource's routes name the parent record `key`
/// and their own record `child`, so a parent's routes and its nested ones share one parameter name.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct RouteParams {
    tenant: Option<String>,
    key: Option<String>,
    child: Option<String>,
    name: Option<String>,
    field: Option<String>,
    filter: Option<String>,
    relation: Option<String>,
}

impl RouteParams {
    pub(crate) fn tenant(&self) -> Option<&str> {
        self.tenant.as_deref()
    }

    pub(crate) fn name(&self) -> laravel::Result<&str> {
        Self::required(&self.name)
    }

    pub(crate) fn field(&self) -> laravel::Result<&str> {
        Self::required(&self.field)
    }

    fn required(value: &Option<String>) -> laravel::Result<&str> {
        value.as_deref().ok_or_else(|| laravel::abort(404))
    }
}

/// The parent a nested resource's routes load before anything else.
pub(crate) struct Parent {
    pub resource: Arc<dyn ErasedResource>,
    /// The URL segment of the nested resource under the parent record.
    pub path: String,
}

/// What a route serves: a resource, at its own URL or nested under a parent record.
#[derive(Clone)]
pub(crate) struct Target {
    pub panel: Arc<Panel>,
    pub resource: Arc<dyn ErasedResource>,
    pub parent: Option<Arc<Parent>>,
}

impl Target {
    async fn nest(&self, request: &Request, params: &RouteParams, write: bool) -> laravel::Result<Option<Nest>> {
        match &self.parent {
            None => Ok(None),
            Some(parent) => {
                let key = RouteParams::required(&params.key)?;
                parent
                    .resource
                    .parent(&self.panel, request, key, &parent.path, write)
                    .await
                    .map(Some)
            }
        }
    }

    fn relation_action_of<'a>(&self, params: &'a RouteParams) -> laravel::Result<RelationAction<'a>> {
        Ok(RelationAction {
            relation: RouteParams::required(&params.relation)?,
            name: RouteParams::required(&params.name)?,
        })
    }

    /// The key of the record the route is about.
    fn record<'a>(&self, params: &'a RouteParams) -> laravel::Result<&'a str> {
        RouteParams::required(if self.parent.is_some() {
            &params.child
        } else {
            &params.key
        })
    }

    async fn acting(&self, request: &Arc<Request>) -> laravel::Result<()> {
        if self.panel.has_activity_log()
            && let Some(user) = self.panel.current_user(request).await?
        {
            crate::access::activity::set_actor(&crate::access::activity::Actor {
                id: user.id,
                name: user.name,
            });
        }
        Ok(())
    }

    async fn acting_owned(&self, request: Request) -> laravel::Result<Request> {
        if !self.panel.has_activity_log() {
            return Ok(request);
        }
        let request = Arc::new(request);
        self.acting(&request).await?;
        Arc::try_unwrap(request).map_err(|_| laravel::abort(500))
    }

    pub async fn index(&self, params: RouteParams, mut request: Request) -> laravel::Result<Page> {
        self.panel.attach_user(&mut request);
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, false).await?;
        self.resource.index(&self.panel, &request, nest.as_ref()).await
    }

    pub async fn create(&self, params: RouteParams, request: Request) -> laravel::Result<Page> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, true).await?;
        self.resource.create(&self.panel, &request, nest.as_ref()).await
    }

    pub async fn store(&self, params: RouteParams, mut request: Request) -> laravel::Result<Redirect> {
        let nest = self.nest(&request, &params, true).await?;
        if let Some(nest) = &nest {
            nest.fill(&mut request);
        }
        let request = self.acting_owned(request).await?;
        self.resource.store(&self.panel, request, nest.as_ref()).await
    }

    pub async fn view(&self, params: RouteParams, request: Request) -> laravel::Result<Page> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, false).await?;
        self.resource
            .view(&self.panel, &request, self.record(&params)?, nest.as_ref())
            .await
    }

    pub async fn edit(&self, params: RouteParams, request: Request) -> laravel::Result<Page> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, true).await?;
        self.resource
            .edit(&self.panel, &request, self.record(&params)?, nest.as_ref())
            .await
    }

    pub async fn update(&self, params: RouteParams, mut request: Request) -> laravel::Result<Redirect> {
        let nest = self.nest(&request, &params, true).await?;
        if let Some(nest) = &nest {
            nest.fill(&mut request);
        }
        let request = self.acting_owned(request).await?;
        self.resource
            .update(&self.panel, request, self.record(&params)?, nest.as_ref())
            .await
    }

    pub async fn destroy(&self, params: RouteParams, request: Request) -> laravel::Result<Redirect> {
        let nest = self.nest(&request, &params, true).await?;
        let request = self.acting_owned(request).await?;
        self.resource
            .destroy(&self.panel, &request, self.record(&params)?, nest.as_ref())
            .await
    }

    pub async fn run_action(&self, params: RouteParams, mut request: Request) -> laravel::Result<Redirect> {
        self.panel.attach_user(&mut request);
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, true).await?;
        self.acting(&request).await?;
        self.resource
            .run_action(
                &self.panel,
                &request,
                RouteParams::required(&params.name)?,
                nest.as_ref(),
            )
            .await
    }

    pub async fn options(&self, params: RouteParams, request: Request) -> laravel::Result<Json<OptionsPage>> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, false).await?;
        self.resource
            .options(
                &self.panel,
                &request,
                RouteParams::required(&params.field)?,
                nest.as_ref(),
            )
            .await
    }

    pub async fn create_option(
        &self,
        params: RouteParams,
        request: Request,
    ) -> laravel::Result<Json<serde_json::Value>> {
        let nest = self.nest(&request, &params, true).await?;
        let request = self.acting_owned(request).await?;
        self.resource
            .create_option(
                &self.panel,
                request,
                RouteParams::required(&params.field)?,
                nest.as_ref(),
            )
            .await
    }

    pub async fn create_option_state(
        &self,
        params: RouteParams,
        request: Request,
    ) -> laravel::Result<Json<LiveResponse>> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, true).await?;
        self.resource
            .create_option_state(
                &self.panel,
                request,
                RouteParams::required(&params.field)?,
                nest.as_ref(),
            )
            .await
    }

    pub async fn filter_options(&self, params: RouteParams, request: Request) -> laravel::Result<Json<OptionsPage>> {
        let nest = self.nest(&request, &params, false).await?;
        self.resource
            .filter_options(
                &self.panel,
                &request,
                RouteParams::required(&params.filter)?,
                nest.as_ref(),
            )
            .await
    }

    pub async fn action_options(&self, params: RouteParams, request: Request) -> laravel::Result<Json<OptionsPage>> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, false).await?;
        self.resource
            .action_options(
                &self.panel,
                &request,
                RouteParams::required(&params.name)?,
                RouteParams::required(&params.field)?,
                nest.as_ref(),
            )
            .await
    }

    pub async fn relation_action(&self, params: RouteParams, mut request: Request) -> laravel::Result<Redirect> {
        self.panel.attach_user(&mut request);
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, true).await?;
        self.acting(&request).await?;
        self.resource
            .relation_action(
                &self.panel,
                &request,
                self.record(&params)?,
                self.relation_action_of(&params)?,
                nest.as_ref(),
            )
            .await
    }

    pub async fn relation_action_options(
        &self,
        params: RouteParams,
        request: Request,
    ) -> laravel::Result<Json<OptionsPage>> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, true).await?;
        self.resource
            .relation_action_options(
                &self.panel,
                &request,
                self.record(&params)?,
                self.relation_action_of(&params)?,
                RouteParams::required(&params.field)?,
                nest.as_ref(),
            )
            .await
    }

    /// A live request of the form: of the record's when the route names one, else of the create form.
    pub async fn form_state(&self, params: RouteParams, request: Request) -> laravel::Result<Json<LiveResponse>> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, true).await?;
        let key = self.record(&params).ok();
        self.resource
            .form_state(&self.panel, Arc::clone(&request), key, nest.as_ref())
            .await
    }

    pub async fn action_form_state(
        &self,
        params: RouteParams,
        request: Request,
    ) -> laravel::Result<Json<LiveResponse>> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, false).await?;
        self.resource
            .action_form_state(
                &self.panel,
                Arc::clone(&request),
                RouteParams::required(&params.name)?,
                nest.as_ref(),
            )
            .await
    }

    pub async fn collection_page(&self, slug: &str, params: RouteParams, request: Request) -> laravel::Result<Page> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, false).await?;
        self.resource
            .collection_page(&self.panel, &request, slug, nest.as_ref())
            .await
    }

    pub async fn record_page(&self, slug: &str, params: RouteParams, request: Request) -> laravel::Result<Page> {
        let request = Arc::new(request);
        let nest = self.nest(&request, &params, false).await?;
        self.resource
            .record_page(&self.panel, &request, self.record(&params)?, slug, nest.as_ref())
            .await
    }
}

pub(crate) async fn dashboard(panel: &Panel, request: Request) -> laravel::Result<Page> {
    panel.dashboard(&Arc::new(request)).await
}

pub(crate) async fn page(panel: &Panel, page: &dyn ErasedPage, request: Request) -> laravel::Result<Page> {
    page.show(panel, &Arc::new(request)).await
}
