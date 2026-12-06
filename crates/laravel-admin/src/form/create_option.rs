use std::future::Future;
use std::sync::Arc;

use laravel::http::{Json, Request};
use laravel::model::Model;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{Field, Form, FormState, LiveRequest, LiveResponse, NO_VALUES, apply_overrides};
use crate::form::choice::{BoxFuture as Loaded, Choice, record, text};
use crate::panel::Panel;
use crate::resource::{BoxFuture, Resource, allow};

type Authorize = Arc<dyn for<'a> Fn(&'a Request) -> BoxFuture<'a, laravel::Result<bool>> + Send + Sync>;
type Edit = Arc<dyn Fn(Form) -> Form + Send + Sync>;
type Using = Arc<dyn Fn(FormState) -> Loaded<Value> + Send + Sync>;
type Through = Arc<dyn for<'a> Fn(&'a Panel, Request) -> BoxFuture<'a, laravel::Result<Value>> + Send + Sync>;

#[derive(Clone)]
enum Persist {
    Resource(Through),
    Using(Using),
}

#[derive(Clone, Default)]
pub(super) struct CreateOption {
    base: Option<Arc<dyn Fn() -> Form + Send + Sync>>,
    edits: Vec<Edit>,
    label: Option<String>,
    authorize: Option<Authorize>,
    persist: Option<Persist>,
}

impl std::fmt::Debug for CreateOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CreateOption")
    }
}

impl CreateOption {
    pub fn form(&self) -> Form {
        let form = self.base.as_ref().map_or_else(Form::make, |base| base());
        self.edits.iter().fold(form, |form, edit| edit(form))
    }

    pub fn ready(&self) -> bool {
        self.persist.is_some()
    }

    pub async fn allowed(&self, request: &Request) -> laravel::Result<Option<bool>> {
        match &self.authorize {
            Some(authorize) => Ok(Some(authorize(request).await?)),
            None => Ok(None),
        }
    }

    pub async fn create(&self, panel: &Panel, request: Request, values: Map<String, Value>) -> laravel::Result<Value> {
        match &self.persist {
            Some(Persist::Resource(create)) => create(panel, request).await,
            Some(Persist::Using(create)) => create(FormState::new(Arc::new(request), values)).await,
            None => Err(laravel::abort(404)),
        }
    }
}

impl Field {
    pub(super) fn create_option_mut(&mut self) -> &mut CreateOption {
        Arc::make_mut(self.create_option.get_or_insert_with(Arc::default))
    }

    pub(super) fn create_option_in(mut self, edit: impl FnOnce(&mut CreateOption)) -> Self {
        edit(self.create_option_mut());
        self
    }

    pub(super) fn creatable(&self) -> Option<&CreateOption> {
        self.create_option.as_deref().filter(|option| option.ready())
    }
}

pub(super) fn through_resource<R: Resource>(option: &mut CreateOption) {
    option.base = Some(Arc::new(crate::resource::create_option::form::<R>));
    option.authorize = Some(Arc::new(|request| Box::pin(R::can_create(request))));
    option.persist = Some(Persist::Resource(Arc::new(|panel, request| {
        Box::pin(crate::resource::create_option::create::<R>(panel, request))
    })));
}

pub(super) fn edited(option: &mut CreateOption, edit: Edit) {
    option.edits.push(edit);
}

pub(super) fn labelled(option: &mut CreateOption, label: String) {
    option.label = Some(label);
}

pub(super) fn authorized(option: &mut CreateOption, authorize: Authorize) {
    option.authorize = Some(authorize);
}

pub(super) fn using<M, F, Fut>(option: &mut CreateOption, create: F)
where
    M: Model + Serialize,
    F: Fn(FormState) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<M>> + Send + 'static,
{
    option.persist = Some(Persist::Using(Arc::new(move |state| {
        let created = create(state);
        Box::pin(async move {
            let created = created.await?;
            Ok(record(&created).get(M::META.key.name()).cloned().unwrap_or(Value::Null))
        })
    })));
}

impl Form {
    pub(super) async fn publish_create_options(&mut self, state: Option<&FormState>) -> laravel::Result<()> {
        let Some(url) = self.create_option_url.clone() else {
            return Ok(());
        };
        for index in 0..self.fields.len() {
            let field = &self.fields[index];
            let Some(option) = field.creatable() else { continue };
            let label = option
                .label
                .clone()
                .unwrap_or_else(|| crate::i18n::lang::with_label("create_option.create_named", &field.label));
            let endpoint = format!("{url}/{}", field.name);
            let form = option.form().state_url(format!("{endpoint}/form-state"));
            let form = form.resolve_inner(&NO_VALUES, state).await?;
            self.fields[index].props.insert(
                "createOption".into(),
                json!({ "url": endpoint, "label": label, "form": form }),
            );
        }
        Ok(())
    }

    fn creatable_field(&self, name: &str) -> laravel::Result<(&Field, &CreateOption)> {
        let field = self.named(name).ok_or_else(|| laravel::abort(404))?;
        let option = field.creatable().ok_or_else(|| laravel::abort(404))?;
        Ok((field, option))
    }

    pub(crate) async fn create_option(
        &self,
        panel: &Panel,
        name: &str,
        request: Request,
        parent_allows: bool,
    ) -> laravel::Result<Choice> {
        let (field, option) = self.creatable_field(name)?;
        allow(option.allowed(&request).await?.unwrap_or(parent_allows))?;
        let form = option.form();
        let request = Arc::new(request);
        let state = FormState::new(Arc::clone(&request), request.parse()?);
        let validated = form.validate_state(&state).await?;
        let overrides = form.overrides(&validated, &state);
        drop(state);
        let mut request = Arc::try_unwrap(request).map_err(|_| laravel::abort(500))?;
        apply_overrides(&mut request, overrides);
        let key = option.create(panel, request, validated.values).await?;
        let found = match &field.source {
            Some(source) => source.loader.find(std::slice::from_ref(&key)).await?,
            None => Vec::new(),
        };
        Ok(found.into_iter().next().unwrap_or_else(|| Choice {
            label: text(&key),
            value: key,
        }))
    }

    pub(crate) async fn create_option_state(
        &self,
        name: &str,
        request: Arc<Request>,
        parent_allows: bool,
    ) -> laravel::Result<Json<LiveResponse>> {
        let (_, option) = self.creatable_field(name)?;
        allow(option.allowed(&request).await?.unwrap_or(parent_allows))?;
        let live = LiveRequest::from_request(&request)?;
        let state = live.state(request);
        Ok(Json(option.form().react(&state, &live.validate).await?))
    }
}

macro_rules! create_option_builder {
    ($name:ident) => {
        impl $name {
            #[must_use]
            pub fn create_option_resource<R: crate::Resource>(self) -> Self {
                Self(self.0.create_option_in(create_option::through_resource::<R>))
            }

            #[must_use]
            pub fn create_option_form(self, edit: impl Fn(crate::Form) -> crate::Form + Send + Sync + 'static) -> Self {
                Self(
                    self.0
                        .create_option_in(|option| create_option::edited(option, std::sync::Arc::new(edit))),
                )
            }

            #[must_use]
            pub fn create_option_using<M, F, Fut>(self, create: F) -> Self
            where
                M: laravel::model::Model + serde::Serialize,
                F: Fn(crate::FormState) -> Fut + Send + Sync + 'static,
                Fut: std::future::Future<Output = laravel::Result<M>> + Send + 'static,
            {
                Self(
                    self.0
                        .create_option_in(|option| create_option::using(option, create)),
                )
            }

            #[must_use]
            pub fn create_option_authorize<F>(self, authorize: F) -> Self
            where
                F: for<'a> Fn(&'a laravel::http::Request) -> crate::resource::BoxFuture<'a, laravel::Result<bool>>
                    + Send
                    + Sync
                    + 'static,
            {
                Self(
                    self.0
                        .create_option_in(|option| create_option::authorized(option, std::sync::Arc::new(authorize))),
                )
            }

            #[must_use]
            pub fn create_option_label(self, label: impl Into<String>) -> Self {
                Self(
                    self.0
                        .create_option_in(|option| create_option::labelled(option, label.into())),
                )
            }
        }
    };
}

pub(super) use create_option_builder;
