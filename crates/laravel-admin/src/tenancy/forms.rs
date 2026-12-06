//! The tenant registration and profile pages.

use std::marker::PhantomData;
use std::sync::Arc;

use laravel::http::Request;
use laravel::inertia::Page;
use laravel::model::{CreateBuilder, UpdateBuilder};
use laravel::prelude::Redirect;
use serde_json::{Value, json};

use crate::Tenant;
use crate::form::choice::{OptionsPage, record};
use crate::form::{FormState, LiveRequest, LiveResponse};
use crate::notification::Notification;
use crate::panel::Panel;
use crate::panel::navigation::Crumb;
use crate::resource::{BoxFuture, Place, Resource, allow, render, resource_form, resource_json, submit};
use crate::tenancy::Summary;
use crate::tenancy::reject_reserved_slug;

/// The registration ("New team") and profile ("Team settings") pages, which reuse a resource of the
/// tenant model: its form, its input, and its create and edit pages.
pub(crate) trait ErasedTenantForm: Send + Sync {
    fn show<'a>(&'a self, panel: &'a Panel, request: &'a Arc<Request>) -> BoxFuture<'a, laravel::Result<Page>>;
    fn save<'a>(&'a self, panel: &'a Panel, request: Request) -> BoxFuture<'a, laravel::Result<Redirect>>;
    fn form_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<LiveResponse>>>;
    fn options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<OptionsPage>>>;
    fn create_option<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<Value>>>;
    fn create_option_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<LiveResponse>>>;
}

pub(crate) struct Registration<R>(PhantomData<fn() -> R>);
pub(crate) struct Profile<R>(PhantomData<fn() -> R>);

impl<R> Registration<R> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<R> Profile<R> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<R: Resource> ErasedTenantForm for Registration<R>
where
    R::Model: Tenant,
{
    fn show<'a>(&'a self, panel: &'a Panel, request: &'a Arc<Request>) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            allow(R::can_create(request).await?)?;
            let place = Place::at(panel.registration_url());
            let form = resource_form::<R>(&place);
            let values = form.query_values(request).await?;
            let state = FormState::new(Arc::clone(request), form.initial(&values));
            let form = form.resolve_in(&state).await?;
            let title = crate::i18n::lang::with_label(
                "resource.new",
                &crate::i18n::lang::resource_label(R::slug(), R::label()),
            );
            let mut resource = resource_json::<R>(request, &place).await?;
            resource["indexUrl"] = panel.base().into();
            let props = json!({
                "title": title,
                "resource": resource,
                "form": form,
                "values": values,
                "action": { "url": place.url, "method": "post" },
                "breadcrumbs": [{ "label": title, "url": null }],
            });
            render(panel, request, "admin/resources/Create", props).await
        })
    }

    fn save<'a>(&'a self, panel: &'a Panel, request: Request) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            allow(R::can_create(&request).await?)?;
            let place = Place::at(panel.registration_url());
            let form = resource_form::<R>(&place);
            let (request, validated) = submit(&form, request, None::<R::Model>).await?;
            let values = validated.values;
            reject_reserved_slug::<R::Model>(panel, &values)?;
            let input = request.validate::<R::Input>().await?;
            let tenant = laravel::db::transaction(async |_| {
                let tenant = CreateBuilder::<R::Model>::new().fill(input).await?;
                form.sync_relations(&tenant, &values).await?;
                R::Model::registered(&request, &tenant).await?;
                Ok(tenant)
            })
            .await?;
            Notification::make()
                .title(crate::i18n::lang::with_label(
                    "resource.created",
                    &crate::i18n::lang::resource_label(R::slug(), R::label()),
                ))
                .success()
                .send()?;
            Ok(Redirect::to(panel.tenant_link(&request, &Summary::of(&tenant))))
        })
    }

    fn form_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<LiveResponse>>> {
        Box::pin(async move {
            allow(R::can_create(&request).await?)?;
            let form = resource_form::<R>(&Place::at(panel.registration_url()));
            let live = LiveRequest::from_request(&request)?;
            let state = live.state(Arc::clone(&request));
            Ok(laravel::http::Json(form.react(&state, &live.validate).await?))
        })
    }

    fn options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<OptionsPage>>> {
        Box::pin(async move {
            allow(R::can_create(request).await?)?;
            resource_form::<R>(&Place::at(panel.registration_url()))
                .options(field, request)
                .await
        })
    }

    fn create_option<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<Value>>> {
        Box::pin(async move {
            let allowed = R::can_create(&request).await?;
            allow(allowed)?;
            let form = resource_form::<R>(&Place::at(panel.registration_url()));
            let option = form.create_option(panel, field, request, allowed).await?;
            Ok(laravel::http::Json(json!({ "option": option })))
        })
    }

    fn create_option_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<LiveResponse>>> {
        Box::pin(async move {
            let allowed = R::can_create(&request).await?;
            allow(allowed)?;
            resource_form::<R>(&Place::at(panel.registration_url()))
                .create_option_state(field, request, allowed)
                .await
        })
    }
}

impl<R: Resource> ErasedTenantForm for Profile<R>
where
    R::Model: Tenant,
{
    fn show<'a>(&'a self, panel: &'a Panel, request: &'a Arc<Request>) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            let model = current::<R>(request)?;
            allow(R::can_update(request, &model).await?)?;
            let place = Place::at(panel.profile_url());
            let form = resource_form::<R>(&place);
            let record = record(&model);
            let mut values = form.values(&record);
            values.extend(form.relation_values(&model).await?);
            let state = FormState::new(Arc::clone(request), form.initial(&values)).with_record(model.clone());
            let form = form.resolve_in(&state).await?;
            let title = crate::i18n::lang::with_label(
                "tenant.settings_title",
                &crate::i18n::lang::resource_label(R::slug(), R::label()),
            );
            let mut resource = resource_json::<R>(request, &place).await?;
            resource["indexUrl"] = panel.dashboard_url().into();
            let props = json!({
                "title": title,
                "resource": resource,
                "values": values,
                "relations": [],
                "form": form,
                "action": { "url": place.url, "method": "put" },
                "deleteUrl": null,
                "breadcrumbs": panel.breadcrumbs(Vec::<Crumb>::new(), &title),
            });
            render(panel, request, "admin/resources/Edit", props).await
        })
    }

    fn save<'a>(&'a self, panel: &'a Panel, request: Request) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            let mut model = current::<R>(&request)?;
            allow(R::can_update(&request, &model).await?)?;
            let place = Place::at(panel.profile_url());
            let form = resource_form::<R>(&place);
            let (request, validated) = submit(&form, request, Some(model.clone())).await?;
            let values = validated.values;
            reject_reserved_slug::<R::Model>(panel, &values)?;
            let input = request.validate::<R::Input>().await?;
            laravel::db::transaction(async |_| {
                UpdateBuilder::new(&mut model).fill(input).await?;
                form.sync_relations(&model, &values).await
            })
            .await?;
            Notification::make()
                .title(crate::i18n::lang::with_label(
                    "resource.updated",
                    &crate::i18n::lang::resource_label(R::slug(), R::label()),
                ))
                .success()
                .send()?;
            Ok(Redirect::to(panel.tenant_profile_link(&request, &Summary::of(&model))))
        })
    }

    fn form_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<LiveResponse>>> {
        Box::pin(async move {
            let model = current::<R>(&request)?;
            allow(R::can_update(&request, &model).await?)?;
            let form = resource_form::<R>(&Place::at(panel.profile_url()));
            let live = LiveRequest::from_request(&request)?;
            let state = live.state(Arc::clone(&request)).with_record(model);
            Ok(laravel::http::Json(form.react(&state, &live.validate).await?))
        })
    }

    fn options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<OptionsPage>>> {
        Box::pin(async move {
            let model = current::<R>(request)?;
            allow(R::can_update(request, &model).await?)?;
            resource_form::<R>(&Place::at(panel.profile_url()))
                .options(field, request)
                .await
        })
    }

    fn create_option<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<Value>>> {
        Box::pin(async move {
            let model = current::<R>(&request)?;
            let allowed = R::can_update(&request, &model).await?;
            allow(allowed)?;
            let form = resource_form::<R>(&Place::at(panel.profile_url()));
            let option = form.create_option(panel, field, request, allowed).await?;
            Ok(laravel::http::Json(json!({ "option": option })))
        })
    }

    fn create_option_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<laravel::http::Json<LiveResponse>>> {
        Box::pin(async move {
            let model = current::<R>(&request)?;
            let allowed = R::can_update(&request, &model).await?;
            allow(allowed)?;
            resource_form::<R>(&Place::at(panel.profile_url()))
                .create_option_state(field, request, allowed)
                .await
        })
    }
}

/// The active tenant, as the profile resource's model.
fn current<R: Resource>(request: &Request) -> laravel::Result<R::Model>
where
    R::Model: Tenant,
{
    R::Model::current(request).cloned().ok_or_else(|| laravel::abort(404))
}
