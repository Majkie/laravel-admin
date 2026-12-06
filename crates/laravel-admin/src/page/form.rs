use std::future::Future;
use std::marker::PhantomData;
use std::sync::Arc;

use laravel::http::{Json, Request};
use laravel::inertia::Page as InertiaPage;
use laravel::prelude::Redirect;
use laravel::validation::ValidatesRequest;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::action::{Action, Placement, RecordLabels};
use crate::form::choice::OptionsPage;
use crate::form::{Form, FormState, LiveResponse, apply_overrides};
use crate::notification::Notification;
use crate::page::{ErasedPage, Page};
use crate::panel::Panel;
use crate::panel::navigation::NavMeta;
use crate::resource::{BoxFuture, Handle, allow, render};

pub trait FormPage: Page {
    type Input: DeserializeOwned + ValidatesRequest + Send + 'static;

    fn form(form: Form) -> Form;

    fn save(request: &Request, input: Self::Input) -> impl Future<Output = laravel::Result<()>> + Send;

    fn fill(request: &Request) -> impl Future<Output = laravel::Result<Map<String, Value>>> + Send {
        let _ = request;
        async { Ok(Map::new()) }
    }

    fn description() -> Option<String> {
        None
    }

    fn submit_label() -> String {
        crate::i18n::lang::trans("actions.save_changes")
    }

    fn saved_message() -> String {
        crate::i18n::lang::trans("form.saved")
    }

    fn header_actions() -> Vec<Action> {
        Vec::new()
    }

    fn can_save(request: &Request) -> impl Future<Output = laravel::Result<bool>> + Send {
        Self::can_view(request)
    }
}

pub(crate) trait ErasedFormPage: Send + Sync {
    fn save<'a>(&'a self, panel: &'a Panel, request: Request) -> BoxFuture<'a, laravel::Result<Redirect>>;
    fn form_state<'a>(&'a self, request: Arc<Request>) -> BoxFuture<'a, laravel::Result<Json<LiveResponse>>>;
    fn options<'a>(
        &'a self,
        request: Arc<Request>,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>>;
    fn run_action<'a>(&'a self, request: Request, name: &'a str) -> BoxFuture<'a, laravel::Result<Redirect>>;
}

pub(crate) struct FormHandle<P>(PhantomData<fn() -> P>);

impl<P> FormHandle<P> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

fn page_url<P: Page>(panel: &Panel) -> String {
    format!("{}/{}", panel.prefix(), P::slug())
}

fn page_form<P: FormPage>(panel: &Panel) -> Form {
    let url = page_url::<P>(panel);
    P::form(Form::make())
        .options_url(format!("{url}/options"))
        .state_url(format!("{url}/form-state"))
}

async fn header_actions<P: FormPage>(request: &Request, url: &str) -> laravel::Result<Value> {
    let mut actions = Vec::new();
    let mut shown = Vec::new();
    for action in P::header_actions() {
        if action.permitted(request).await? {
            actions.push(
                action
                    .describe(Placement::Header, &RecordLabels::default(), None, &[], false)
                    .await?,
            );
            shown.push(json!({ "name": action.name(), "url": null, "values": null }));
        }
    }
    Ok(json!({
        "actionsUrl": format!("{url}/actions"),
        "actions": actions,
        "row": { "key": "", "actions": shown },
    }))
}

impl<P: FormPage> ErasedPage for FormHandle<P> {
    fn slug(&self) -> String {
        P::slug()
    }

    fn nav(&self) -> NavMeta {
        ErasedPage::nav(&Handle::<P>::new())
    }

    fn visible<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move { Ok(P::can_view(request).await? && P::show_in_navigation(request).await?) })
    }

    fn badge<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<Option<String>>> {
        Box::pin(P::navigation_badge(request))
    }

    fn show<'a>(&'a self, panel: &'a Panel, request: &'a Arc<Request>) -> BoxFuture<'a, laravel::Result<InertiaPage>> {
        Box::pin(async move {
            allow(P::can_view(request).await?)?;
            let url = page_url::<P>(panel);
            let form = page_form::<P>(panel);
            let filled = P::fill(request).await?;
            let given = form
                .values(&filled)
                .into_iter()
                .filter(|(name, _)| filled.contains_key(name))
                .collect();
            let values = form.initial(&given);
            let state = FormState::new(Arc::clone(request), values.clone());
            let form = form.resolve_in(&state).await?;
            let mut props = P::props(request).await?;
            props.insert("title".into(), P::title().into());
            props.insert("description".into(), json!(P::description()));
            props.insert(
                "breadcrumbs".into(),
                panel.breadcrumbs(panel.parent_trail(P::navigation_parent()), &P::title()),
            );
            props.insert("form".into(), serde_json::to_value(form)?);
            props.insert("values".into(), Value::Object(values));
            props.insert("action".into(), json!({ "url": url, "method": "post" }));
            props.insert("submitLabel".into(), P::submit_label().into());
            props.insert("canSave".into(), P::can_save(request).await?.into());
            props.insert("headerActions".into(), header_actions::<P>(request, &url).await?);
            render(
                panel,
                request,
                &crate::page::component_of::<P>(Some("admin/FormPage")),
                Value::Object(props),
            )
            .await
        })
    }

    fn form_page(&self) -> Option<&dyn ErasedFormPage> {
        Some(self)
    }
}

impl<P: FormPage> ErasedFormPage for FormHandle<P> {
    fn save<'a>(&'a self, panel: &'a Panel, request: Request) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            allow(P::can_save(&request).await?)?;
            let form = page_form::<P>(panel);
            let request = Arc::new(request);
            let state = FormState::new(Arc::clone(&request), request.parse()?);
            let validated = form.validate_state(&state).await?;
            let overrides = form.overrides(&validated, &state);
            drop(state);
            let mut request = Arc::try_unwrap(request).map_err(|_| laravel::abort(500))?;
            apply_overrides(&mut request, overrides);
            let input = request.validate::<P::Input>().await?;
            P::save(&request, input).await?;
            Notification::make().title(P::saved_message()).success().send()?;
            Ok(Redirect::to(page_url::<P>(panel)))
        })
    }

    fn form_state<'a>(&'a self, request: Arc<Request>) -> BoxFuture<'a, laravel::Result<Json<LiveResponse>>> {
        Box::pin(async move {
            allow(P::can_save(&request).await?)?;
            let live = crate::form::LiveRequest::from_request(&request)?;
            let state = live.state(Arc::clone(&request));
            let form = P::form(Form::make());
            Ok(Json(form.react(&state, &live.validate).await?))
        })
    }

    fn options<'a>(
        &'a self,
        request: Arc<Request>,
        field: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>> {
        Box::pin(async move {
            allow(P::can_save(&request).await?)?;
            P::form(Form::make()).options(field, &request).await
        })
    }

    fn run_action<'a>(&'a self, request: Request, name: &'a str) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            allow(P::can_view(&request).await?)?;
            let action = P::header_actions()
                .into_iter()
                .find(|action| action.name() == name)
                .ok_or_else(|| laravel::abort(404))?;
            if !action.permitted(&request).await? {
                return Err(laravel::abort(403));
            }
            action.run_header(&Arc::new(request)).await
        })
    }
}
