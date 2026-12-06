//! [`ErasedResource`]: a [`Resource`] behind a trait object, so a panel can hold resources of any model.

use std::marker::PhantomData;
use std::sync::Arc;

use laravel::http::{Json, Request};
use laravel::inertia::{self, Page, Props};
use laravel::model::Model;
use laravel::prelude::Redirect;
use laravel::task;
use serde_json::{Map, Value, json};

use super::operations::log;
use crate::BoxFuture;
use crate::Resource;
use crate::form::choice::{OptionsPage, record};
use crate::form::{Form, FormState, LiveRequest, LiveResponse};
use crate::infolist::Infolist;
use crate::live::Op;
use crate::panel::Panel;
use crate::panel::navigation::{Crumb, NavMeta};
use crate::resource::Nest;
use crate::resource::Place;
use crate::resource::allow;
use crate::resource::create_option;
use crate::resource::create_with;
use crate::resource::destroy_with;
use crate::resource::done;
use crate::resource::find;
use crate::resource::find_for_view;
use crate::resource::home_url;
use crate::resource::key_of;
use crate::resource::record_tabs;
use crate::resource::related;
use crate::resource::relation::{Owner, Relation, RelationAction};
use crate::resource::render;
use crate::resource::render_with;
use crate::resource::resource_form;
use crate::resource::resource_json;
use crate::resource::resource_table;
use crate::resource::tabs_for;
use crate::resource::trash_banner;
use crate::resource::update_with;
use crate::resource::with_chrome;
use crate::resource::with_saved_views;
use crate::table::Table;
use crate::tenancy::{self, Ownership, Resolver};

pub(crate) type Nested = (String, Arc<dyn ErasedResource>);

pub(crate) trait ErasedResource: Send + Sync {
    fn slug(&self) -> String;
    fn nav(&self) -> NavMeta;
    fn plural_label(&self) -> String;
    fn collection_slugs(&self) -> Vec<String>;
    fn record_slugs(&self) -> Vec<String>;
    /// The resources nested under a record of this one, by URL segment.
    fn nested(&self) -> Vec<Nested>;
    fn can_view_any<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<bool>>;
    fn visible<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<bool>>;
    fn badge<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<Option<String>>>;
    fn can_view_record<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        key: &'a str,
    ) -> BoxFuture<'a, laravel::Result<bool>>;
    fn count(&self) -> BoxFuture<'_, laravel::Result<u64>>;
    fn global_search<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        term: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<crate::global_search::Group>>>;
    /// The resource's operations for the MCP server.
    fn mcp(&self) -> &dyn crate::mcp::Operations;
    fn uses_imports(&self) -> bool;
    fn background<'a>(
        &'a self,
        panel: &'a Panel,
        work: crate::support::background::Work,
    ) -> BoxFuture<'a, laravel::Result<()>>;
    /// The table of the resource's model and how its rows belong to a tenant.
    fn ownership(&self, tenant: &Resolver) -> (String, Ownership);
    /// The resources of its relations, whose models the panel queries too.
    fn related(&self) -> Vec<Arc<dyn ErasedResource>>;
    fn relationship_tables(&self) -> Vec<String>;
    fn label(&self) -> String;
    /// Loads the record `key` as the parent of the nested resource at `path`, and authorizes the
    /// request for it: viewing, or for `write` also updating.
    fn parent<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        key: &'a str,
        path: &'a str,
        write: bool,
    ) -> BoxFuture<'a, laravel::Result<Nest>>;
    /// Takes the request in an `Arc` so lazy props can authorize with it after the handler returns.
    fn index<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>>;
    fn create<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>>;
    fn store<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>>;
    fn edit<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>>;
    fn view<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>>;
    fn update<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        key: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>>;
    fn destroy<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        key: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>>;
    fn run_action<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        name: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>>;
    fn options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>>;
    /// Answers a live request of the resource's form: of the record `key` when editing, else of the create form.
    fn form_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
        key: Option<&'a str>,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<LiveResponse>>>;
    fn action_form_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
        action: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<LiveResponse>>>;
    fn create_option<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<Value>>>;
    fn create_option_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<LiveResponse>>>;
    fn filter_options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        filter: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>>;
    fn action_options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        action: &'a str,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>>;
    /// Runs an action of the table of the record's relation `relation`, which covers the record's rows only.
    fn relation_action<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        action: RelationAction<'a>,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>>;
    fn relation_action_options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        action: RelationAction<'a>,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>>;
    fn collection_page<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        slug: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>>;
    fn record_page<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        slug: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>>;
}

pub(crate) struct Handle<T>(pub PhantomData<fn() -> T>);

impl<T> Handle<T> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<R: Resource> ErasedResource for Handle<R> {
    fn slug(&self) -> String {
        R::slug()
    }

    fn nav(&self) -> NavMeta {
        NavMeta {
            slug: R::slug(),
            label: R::navigation_label(),
            group: R::navigation_group(),
            icon: R::navigation_icon(),
            sort: R::navigation_sort(),
            parent: R::navigation_parent(),
        }
    }

    fn plural_label(&self) -> String {
        R::plural_label()
    }

    fn collection_slugs(&self) -> Vec<String> {
        R::collection_pages().into_iter().map(|page| page.slug).collect()
    }

    fn record_slugs(&self) -> Vec<String> {
        R::record_pages().into_iter().map(|page| page.slug).collect()
    }

    fn nested(&self) -> Vec<Nested> {
        R::relations()
            .into_iter()
            .filter(Relation::is_nested)
            .map(|relation| (relation.slug(), relation.resource()))
            .collect()
    }

    fn can_view_any<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(R::can_view_any(request))
    }

    fn visible<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move { Ok(R::can_view_any(request).await? && R::show_in_navigation(request).await?) })
    }

    fn badge<'a>(&'a self, request: &'a Request) -> BoxFuture<'a, laravel::Result<Option<String>>> {
        Box::pin(R::navigation_badge(request))
    }

    fn can_view_record<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        key: &'a str,
    ) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            if !R::can_view_any(request).await? {
                return Ok(false);
            }
            match find_for_view::<R>(key, &Place::top::<R>(panel)).await {
                Ok(model) => R::can_view(request, &model).await,
                Err(_) => Ok(false),
            }
        })
    }

    fn global_search<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        term: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Option<crate::global_search::Group>>> {
        Box::pin(crate::global_search::search::<R>(panel, request, term))
    }

    fn count(&self) -> BoxFuture<'_, laravel::Result<u64>> {
        Box::pin(tenancy::query::<R::Model>().count())
    }

    fn ownership(&self, tenant: &Resolver) -> (String, Ownership) {
        tenancy::resolve_ownership::<R::Model>(R::tenant_ownership(), tenant)
    }

    fn uses_imports(&self) -> bool {
        R::table(Table::make()).has_import()
    }

    fn background<'a>(
        &'a self,
        panel: &'a Panel,
        work: crate::support::background::Work,
    ) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let place = Place::top::<R>(panel);
            match work {
                crate::support::background::Work::Export(job) => {
                    crate::action::export::perform::<R::Model>(panel, &resource_table::<R>(&place), job).await
                }
                crate::support::background::Work::Import(job) => {
                    crate::action::import::perform::<R>(panel, &place, job).await
                }
            }
        })
    }

    fn mcp(&self) -> &dyn crate::mcp::Operations {
        self
    }

    fn related(&self) -> Vec<Arc<dyn ErasedResource>> {
        R::relations().iter().map(Relation::resource).collect()
    }

    fn relationship_tables(&self) -> Vec<String> {
        R::form(Form::make()).tenant_tables()
    }

    fn label(&self) -> String {
        R::label()
    }

    fn parent<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        key: &'a str,
        path: &'a str,
        write: bool,
    ) -> BoxFuture<'a, laravel::Result<Nest>> {
        Box::pin(async move {
            let relation = R::relations()
                .into_iter()
                .find(|relation| relation.is_nested() && relation.slug() == path)
                .ok_or_else(|| laravel::abort(404))?;
            allow(R::can_view_any(request).await?)?;
            let place = Place::top::<R>(panel);
            let model = find::<R>(key, &place).await?;
            allow(R::can_view(request, &model).await?)?;
            let can_update = R::can_update(request, &model).await?;
            if write {
                allow(can_update)?;
            }
            let record_url = format!("{}/{key}", place.url);
            let value = record(&model)
                .get(R::Model::META.key.name())
                .cloned()
                .unwrap_or(Value::Null);
            Ok(Nest {
                place: Place::scoped(
                    format!("{record_url}/{path}"),
                    relation.foreign_key().unwrap_or_default(),
                    value,
                ),
                trail: vec![
                    Crumb::new(
                        crate::i18n::lang::resource_plural(R::slug(), R::plural_label()),
                        Some(place.url),
                    ),
                    Crumb::new(R::record_title(&model), home_url::<R>(&record_url, can_update)),
                ],
                tabs: record_tabs::<R>(request, &record_url, &model, can_update).await?,
            })
        })
    }

    fn index<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            let place = Place::of::<R>(panel, nest);
            let table = with_saved_views(resource_table::<R>(&place), panel, &place, nest, request).await?;
            let table_request = Arc::clone(request);
            let mut extra = Props::new();
            extra.insert(
                "table",
                inertia::try_lazy(async move || {
                    crate::i18n::lang::localized(&table.load::<R::Model>(&table_request).await?, &R::slug())
                }),
            );
            if let Some(prop) = R::widgets().and_then(|widgets| widgets.defer_for(request, place.scope.clone())) {
                extra.insert("widgets", prop);
            }
            if let Some(prop) = crate::live::page::<R>(panel, request, None) {
                extra.insert("live", prop);
            }
            let props = json!({
                "title": crate::i18n::lang::resource_plural(R::slug(), R::plural_label()),
                "resource": resource_json::<R>(request, &place).await?,
            });
            render_with(
                panel,
                request,
                "admin/resources/Index",
                with_chrome(
                    panel,
                    props,
                    request,
                    nest,
                    vec![],
                    crate::i18n::lang::resource_plural(R::slug(), R::plural_label()),
                    None,
                ),
                extra,
            )
            .await
        })
    }

    fn create<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            allow(R::can_create(request).await?)?;
            let place = Place::of::<R>(panel, nest);
            let form = resource_form::<R>(&place);
            let values = form.query_values(request).await?;
            let state = FormState::new(Arc::clone(request), form.initial(&values));
            let form = form.resolve_in(&state).await?;
            let props = json!({
                "title": crate::i18n::lang::with_label("resource.new", &crate::i18n::lang::resource_label(R::slug(), R::label())),
                "resource": resource_json::<R>(request, &place).await?,
                "form": form,
                "values": values,
                "action": { "url": place.url, "method": "post" },
            });
            let trail = vec![Crumb::new(
                crate::i18n::lang::resource_plural(R::slug(), R::plural_label()),
                Some(place.url.clone()),
            )];
            render(
                panel,
                request,
                "admin/resources/Create",
                with_chrome(panel, props, request, nest, trail, "Create".into(), None),
            )
            .await
        })
    }

    fn store<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            let place = Place::of::<R>(panel, nest);
            let (created, values) = create_with::<R>(&place, request).await?;
            crate::live::record::<R>(panel, Op::Created, &created).await;
            if panel.has_activity_log() {
                log::<R>(panel, key_of(&created), "create", Value::Object(values)).await?;
            }
            done::<R>(&place, "created")
        })
    }

    fn edit<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            let place = Place::of::<R>(panel, nest);
            let model = find::<R>(key, &place).await?;
            let can_update = R::can_update(request, &model).await?;
            allow(can_update)?;
            let can_delete = R::can_delete(request, &model).await?;
            let form = resource_form::<R>(&place);
            let record = record(&model);
            let mut values = form.values(&record);
            let relations = form.relation_values(&model).await?;
            let version = crate::resource::version::of(&record, &relations);
            values.extend(relations);
            let url = format!("{}/{key}", place.url);
            let form = form.state_url(format!("{url}/form-state"));
            let state = FormState::new(Arc::clone(request), form.initial(&values)).with_record(model.clone());
            let owner = Owner {
                url: url.clone(),
                key: record.get(R::Model::META.key.name()).cloned().unwrap_or(Value::Null),
                model: Arc::new(model.clone()),
            };

            let mut extra = Props::new();
            extra.insert(
                "form",
                inertia::try_lazy(async move || {
                    crate::i18n::lang::localized(&form.resolve_in(&state).await?, &R::slug())
                }),
            );
            if let Some(prop) = crate::live::page::<R>(panel, request, Some(key)) {
                extra.insert("live", prop);
            }
            let (panel_copy, relations_request) = (panel.clone(), Arc::clone(request));
            let nested_links = nest.is_none();
            extra.insert(
                "relations",
                inertia::try_lazy(async move || {
                    let loaded = task::map(R::relations(), 4, |relation| {
                        let (panel, request, owner) = (&panel_copy, &relations_request, &owner);
                        async move { relation.load(panel, request, owner, nested_links).await }
                    })
                    .await?;
                    let mut loaded = loaded
                        .into_iter()
                        .filter(|loaded| !loaded.is_null())
                        .collect::<Vec<_>>();
                    loaded
                        .iter_mut()
                        .for_each(|loaded| crate::i18n::lang::localize_in(loaded, None));
                    Ok::<_, laravel::Error>(loaded)
                }),
            );
            let tabs = tabs_for::<R>(request, nest, &url, &model, can_update).await?;
            let trashed = crate::resource::trash::trashed_model(&model);
            let trail = vec![
                Crumb::new(
                    crate::i18n::lang::resource_plural(R::slug(), R::plural_label()),
                    Some(place.url.clone()),
                ),
                Crumb::new(R::record_title(&model), home_url::<R>(&url, can_update)),
            ];
            let props = json!({
                "title": crate::i18n::lang::with_label("resource.edit", &crate::i18n::lang::resource_label(R::slug(), R::label())),
                "resource": resource_json::<R>(request, &place).await?,
                "values": values,
                "version": version,
                "action": { "url": url, "method": "put" },
                "deleteUrl": (can_delete && !trashed).then_some(url),
                "trashed": trash_banner::<R>(request, &place, &model, key).await?,
            });
            render_with(
                panel,
                request,
                "admin/resources/Edit",
                with_chrome(panel, props, request, nest, trail, "Edit".into(), Some(&tabs)),
                extra,
            )
            .await
        })
    }

    fn view<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            if !R::has_view() {
                return Err(laravel::abort(404));
            }
            let place = Place::of::<R>(panel, nest);
            let model = find_for_view::<R>(key, &place).await?;
            allow(R::can_view(request, &model).await?)?;
            let (can_update, can_delete) = (
                R::can_update(request, &model).await?,
                R::can_delete(request, &model).await?,
            );
            let url = format!("{}/{key}", place.url);
            let record = record(&model);
            let infolist = R::infolist(Infolist::make());
            let resolved = if infolist.is_empty() {
                let form = resource_form::<R>(&place);
                let mut values = form.values(&record);
                values.extend(form.relation_values(&model).await?);
                let form = form.resolve_with(&values).await?;
                Infolist::derive(&form, values).await?
            } else {
                infolist.resolve(&record).await?
            };
            let table = resource_table::<R>(&place);
            let actions = table.record_actions(request, &model).await?;
            let tabs = tabs_for::<R>(request, nest, &url, &model, can_update).await?;
            let title = R::record_title(&model);
            let trashed = crate::resource::trash::trashed_model(&model);
            let trail = vec![Crumb::new(
                crate::i18n::lang::resource_plural(R::slug(), R::plural_label()),
                Some(place.url.clone()),
            )];
            let props = json!({
                "title": title,
                "resource": resource_json::<R>(request, &place).await?,
                "record": { "key": key, "title": title },
                "infolist": resolved.schema,
                "values": resolved.values,
                "recordActions": actions,
                "editUrl": can_update.then(|| format!("{url}/edit")),
                "deleteUrl": (can_delete && !trashed).then_some(&url),
                "trashed": trash_banner::<R>(request, &place, &model, key).await?,
            });
            let owner = Owner {
                url: url.clone(),
                key: record.get(R::Model::META.key.name()).cloned().unwrap_or(Value::Null),
                model: Arc::new(model),
            };
            let mut extra = Props::new();
            if let Some(prop) = crate::live::page::<R>(panel, request, Some(key)) {
                extra.insert("live", prop);
            }
            let (panel_copy, relations_request) = (panel.clone(), Arc::clone(request));
            let nested_links = nest.is_none();
            extra.insert(
                "relations",
                inertia::try_lazy(async move || {
                    let relations: Vec<_> = R::relations()
                        .into_iter()
                        .map(|relation| if can_update { relation } else { relation.read_only() })
                        .collect();
                    let loaded = task::map(relations, 4, |relation| {
                        let (panel, request, owner) = (&panel_copy, &relations_request, &owner);
                        async move { relation.load(panel, request, owner, nested_links).await }
                    })
                    .await?;
                    let mut loaded = loaded
                        .into_iter()
                        .filter(|loaded| !loaded.is_null())
                        .collect::<Vec<_>>();
                    loaded
                        .iter_mut()
                        .for_each(|loaded| crate::i18n::lang::localize_in(loaded, None));
                    Ok::<_, laravel::Error>(loaded)
                }),
            );
            render_with(
                panel,
                request,
                "admin/resources/View",
                with_chrome(panel, props, request, nest, trail, title, Some(&tabs)),
                extra,
            )
            .await
        })
    }

    fn update<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        key: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            let place = Place::of::<R>(panel, nest);
            let (updated, before) = update_with::<R>(&place, request, key, false, panel.has_activity_log()).await?;
            crate::live::record::<R>(panel, Op::Updated, &updated).await;
            if let Some(before) = before {
                let changes = crate::access::activity::changes(&before, &record(&updated));
                log::<R>(panel, key_of(&updated), "update", changes).await?;
            }
            done::<R>(&place, "updated")
        })
    }

    fn destroy<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        key: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            let place = Place::of::<R>(panel, nest);
            let snapshot = destroy_with::<R>(&place, request, key, panel.has_activity_log()).await?;
            crate::live::changed::<R>(panel, Op::Deleted, Some(key)).await;
            if let Some((key, snapshot)) = snapshot {
                log::<R>(panel, key, "delete", json!({ "record": snapshot })).await?;
            }
            done::<R>(&place, "deleted")
        })
    }

    fn run_action<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        name: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            let place = Place::of::<R>(panel, nest);
            let redirect = with_saved_views(resource_table::<R>(&place), panel, &place, nest, request)
                .await?
                .run_action::<R::Model>(name, request)
                .await?;
            if !name.starts_with("views:") {
                crate::live::changed::<R>(panel, Op::Changed, None).await;
            }
            if panel.has_activity_log() {
                let (operation, key, payload) = crate::access::activity::action_entry(name, request.parse()?);
                log::<R>(panel, key, &operation, payload).await?;
            }
            Ok(redirect)
        })
    }

    fn options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            let place = Place::of::<R>(panel, nest);
            resource_form::<R>(&place).options(field, request).await
        })
    }

    fn form_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
        key: Option<&'a str>,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<LiveResponse>>> {
        Box::pin(async move {
            let place = Place::of::<R>(panel, nest);
            let form = resource_form::<R>(&place);
            let live = LiveRequest::from_request(&request)?;
            let state = live.state(Arc::clone(&request));
            let state = match key {
                Some(key) => {
                    let model = find::<R>(key, &place).await?;
                    allow(R::can_update(&request, &model).await?)?;
                    state.with_record(model)
                }
                None => {
                    allow(R::can_create(&request).await?)?;
                    state
                }
            };
            Ok(Json(form.react(&state, &live.validate).await?))
        })
    }

    fn action_form_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
        action: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<LiveResponse>>> {
        Box::pin(async move {
            allow(R::can_view_any(&request).await?)?;
            let place = Place::of::<R>(panel, nest);
            resource_table::<R>(&place).action_form_state(action, request).await
        })
    }

    fn create_option<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<Value>>> {
        Box::pin(create_option::store::<R>(panel, request, field, nest))
    }

    fn create_option_state<'a>(
        &'a self,
        panel: &'a Panel,
        request: Arc<Request>,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<LiveResponse>>> {
        Box::pin(create_option::state::<R>(panel, request, field, nest))
    }

    fn filter_options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Request,
        filter: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            let place = Place::of::<R>(panel, nest);
            resource_table::<R>(&place).filter_options(filter, request).await
        })
    }

    fn action_options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        action: &'a str,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            let place = Place::of::<R>(panel, nest);
            resource_table::<R>(&place).action_options(action, field, request).await
        })
    }

    fn relation_action<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        action: RelationAction<'a>,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            let (relation, owner) = related::<R>(panel, request, key, action.relation, nest).await?;
            let redirect = relation.run_action(panel, request, &owner, action.name).await?;
            crate::live::relation_changed::<R>(panel, &relation, key).await;
            if panel.has_activity_log() {
                let (operation, _, mut payload) = crate::access::activity::action_entry(action.name, request.parse()?);
                payload["relation"] = action.relation.into();
                log::<R>(panel, Some(key.to_owned()), &operation, payload).await?;
            }
            Ok(redirect)
        })
    }

    fn relation_action_options<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        action: RelationAction<'a>,
        field: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Json<OptionsPage>>> {
        Box::pin(async move {
            let (relation, owner) = related::<R>(panel, request, key, action.relation, nest).await?;
            relation
                .action_options(panel, request, &owner, action.name, field)
                .await
        })
    }

    fn collection_page<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        slug: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            let page = R::collection_pages()
                .into_iter()
                .find(|page| page.slug == slug)
                .ok_or_else(|| laravel::abort(404))?;
            let place = Place::of::<R>(panel, nest);
            let mut props = match &page.props {
                Some(props) => props(Arc::clone(request)).await?,
                None => Map::new(),
            };
            props.insert("title".into(), page.label.clone().into());
            props.insert("resource".into(), resource_json::<R>(request, &place).await?);
            let trail = vec![Crumb::new(
                crate::i18n::lang::resource_plural(R::slug(), R::plural_label()),
                Some(place.url),
            )];
            render(
                panel,
                request,
                &page.component,
                with_chrome(panel, Value::Object(props), request, nest, trail, page.label, None),
            )
            .await
        })
    }

    fn record_page<'a>(
        &'a self,
        panel: &'a Panel,
        request: &'a Arc<Request>,
        key: &'a str,
        slug: &'a str,
        nest: Option<&'a Nest>,
    ) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            let page = R::record_pages()
                .into_iter()
                .find(|page| page.slug == slug)
                .ok_or_else(|| laravel::abort(404))?;
            let place = Place::of::<R>(panel, nest);
            let model = find::<R>(key, &place).await?;
            allow(R::can_view(request, &model).await?)?;
            let can_update = R::can_update(request, &model).await?;
            let url = format!("{}/{key}", place.url);
            let tabs = tabs_for::<R>(request, nest, &url, &model, can_update).await?;
            let title = R::record_title(&model);
            let trail = vec![
                Crumb::new(
                    crate::i18n::lang::resource_plural(R::slug(), R::plural_label()),
                    Some(place.url.clone()),
                ),
                Crumb::new(title.clone(), home_url::<R>(&url, can_update)),
            ];
            let resource = resource_json::<R>(request, &place).await?;
            let mut props = match &page.props {
                Some(props) => props(Arc::clone(request), model).await?,
                None => Map::new(),
            };
            props.insert("title".into(), page.label.clone().into());
            props.insert("resource".into(), resource);
            props.insert("record".into(), json!({ "key": key, "title": title }));
            render(
                panel,
                request,
                &page.component,
                with_chrome(
                    panel,
                    Value::Object(props),
                    request,
                    nest,
                    trail,
                    page.label,
                    Some(&tabs),
                ),
            )
            .await
        })
    }
}
