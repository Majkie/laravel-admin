//! The work behind a resource's routes: rendering its pages and creating, updating and deleting records.

use std::sync::Arc;

use laravel::db::{self};
use laravel::head::{self, Head};
use laravel::http::Request;
use laravel::inertia::{self, Page, Props};
use laravel::model::{__delete, CreateBuilder, Model, UpdateBuilder};
use laravel::prelude::Redirect;
use laravel::validation::InvalidInput;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::BoxFuture;
use crate::Resource;
use crate::action::{Action, Builtin, DeleteAction, DeleteBulkAction, EditAction, ViewAction};
use crate::form::choice::{record, text};
use crate::form::{Form, FormState, Validated, apply_overrides};
use crate::notification::Notification;
use crate::panel::Panel;
use crate::panel::navigation::{Crumb, Tab, sub_navigation};
use crate::resource::Nest;
use crate::resource::Place;
use crate::resource::relation::{Owner, Relation};
use crate::table::Table;
use crate::tenancy::{self};

/// The relation with this URL segment of the record `key`, and the record as its owner.
///
/// Relation tables only show on the edit page, so using them needs [`Resource::can_update`].
pub(crate) async fn related<R: Resource>(
    panel: &Panel,
    request: &Request,
    key: &str,
    slug: &str,
    nest: Option<&Nest>,
) -> laravel::Result<(Relation, Owner)> {
    let relation = R::relations()
        .into_iter()
        .find(|relation| relation.slug() == slug)
        .ok_or_else(|| laravel::abort(404))?;
    allow(R::can_view_any(request).await?)?;
    let place = Place::of::<R>(panel, nest);
    let model = find::<R>(key, &place).await?;
    allow(R::can_update(request, &model).await?)?;
    let owner = Owner {
        url: format!("{}/{key}", place.url),
        key: record(&model)
            .get(R::Model::META.key.name())
            .cloned()
            .unwrap_or(Value::Null),
        model: Arc::new(model),
    };
    Ok((relation, owner))
}

pub(super) async fn trash_banner<R: Resource>(
    request: &Request,
    place: &Place,
    model: &R::Model,
    key: &str,
) -> laravel::Result<Value> {
    if !crate::resource::trash::trashed_model(model) {
        return Ok(Value::Null);
    }
    let table = resource_table::<R>(place);
    let can_restore = table.has_action("restore") && R::can_restore(request, model).await?;
    let can_force_delete = table.has_action("force_delete") && R::can_force_delete(request, model).await?;
    Ok(json!({
        "deletedAt": record(model).get(crate::resource::trash::COLUMN),
        "key": key,
        "actionsUrl": format!("{}/actions", place.url),
        "indexUrl": place.url,
        "canRestore": can_restore,
        "canForceDelete": can_force_delete,
    }))
}

/// The page an index or breadcrumb should open for a record: its view page, else its edit page.
pub(super) fn home_url<R: Resource>(record_url: &str, can_update: bool) -> Option<String> {
    if R::has_view() {
        Some(record_url.to_owned())
    } else {
        can_update.then(|| format!("{record_url}/edit"))
    }
}

/// A record's sub-navigation: View and Edit when allowed, its custom pages, and its nested resources.
pub(super) async fn record_tabs<R: Resource>(
    request: &Request,
    record_url: &str,
    model: &R::Model,
    can_update: bool,
) -> laravel::Result<Vec<Tab>> {
    let mut tabs = Vec::new();
    if R::has_view() {
        tabs.push(Tab::new("View", record_url, Some("eye")));
    }
    if can_update {
        tabs.push(Tab::new("Edit", format!("{record_url}/edit"), Some("pencil")));
    }
    if R::can_view(request, model).await? {
        for page in R::record_pages() {
            tabs.push(Tab::new(
                page.label,
                format!("{record_url}/{}", page.slug),
                page.icon.as_deref(),
            ));
        }
        for relation in R::relations().iter().filter(|relation| relation.is_nested()) {
            if relation.resource().can_view_any(request).await? {
                tabs.push(Tab::new(
                    relation.heading(),
                    format!("{record_url}/{}", relation.slug()),
                    Some("list"),
                ));
            }
        }
    }
    Ok(tabs)
}

/// The tabs of the record's pages: its own, or when nested those of the parent record.
pub(super) async fn tabs_for<R: Resource>(
    request: &Request,
    nest: Option<&Nest>,
    record_url: &str,
    model: &R::Model,
    can_update: bool,
) -> laravel::Result<Vec<Tab>> {
    match nest {
        Some(nest) => Ok(nest.tabs.clone()),
        None => record_tabs::<R>(request, record_url, model, can_update).await,
    }
}

/// Adds `breadcrumbs` and, for a nested page or one with `tabs`, `subNavigation` to the props.
pub(crate) fn with_chrome(
    panel: &Panel,
    mut props: Value,
    request: &Request,
    nest: Option<&Nest>,
    trail: Vec<Crumb>,
    current: String,
    tabs: Option<&[Tab]>,
) -> Value {
    let mut full = nest.map(|nest| nest.trail.clone()).unwrap_or_default();
    full.extend(trail);
    props["breadcrumbs"] = panel.breadcrumbs(full, &current);
    if let Some(tabs) = tabs.or_else(|| nest.map(|nest| nest.tabs.as_slice())) {
        props["subNavigation"] = sub_navigation(tabs, request.path());
    }
    props
}

/// The form of a resource at `place`, without the foreign key a nested place sets itself.
pub(super) fn form_in<R: Resource>(place: &Place) -> Form {
    let mut form = R::form(Form::make());
    if let Some(foreign_key) = place.foreign_key() {
        form = form.without(foreign_key);
    }
    if let Some(column) = tenancy::hidden_column::<R::Model>() {
        form = form.without(&column);
    }
    form
}

/// The resource's form, searching relationship options at the resource's `options` endpoint.
pub(crate) fn resource_form<R: Resource>(place: &Place) -> Form {
    form_in::<R>(place)
        .options_url(format!("{}/options", place.url))
        .create_option_url(format!("{}/create-option", place.url))
        .state_url(format!("{}/form-state", place.url))
}

/// Validates the request against the form, with `model` as the record being edited, and swaps the values of
/// the fields the form ignored (hidden or disabled ones) for the record's own, so the resource's typed input
/// never sees what the form refused.
pub(crate) async fn submit<M: Model + Serialize>(
    form: &Form,
    request: Request,
    model: Option<M>,
) -> laravel::Result<(Request, Validated)> {
    let request = Arc::new(request);
    let mut state = FormState::new(Arc::clone(&request), request.parse()?);
    if let Some(model) = model {
        state = state.with_record(model);
    }
    let validated = form.validate_state(&state).await?;
    let overrides = form.overrides(&validated, &state);
    drop(state);
    let mut request = Arc::try_unwrap(request).map_err(|_| laravel::abort(500))?;
    apply_overrides(&mut request, overrides);
    Ok((request, validated))
}

/// Writes the model, then syncs the form's many-to-many fields to it, in one transaction when there are any.
async fn save<M: Model>(
    form: &Form,
    values: &Map<String, Value>,
    write: impl AsyncFnOnce() -> laravel::Result<M>,
) -> laravel::Result<M> {
    if !form.has_relations() {
        return write().await;
    }
    db::transaction(async |_| {
        let model = write().await?;
        form.sync_relations(&model, values).await?;
        Ok(model)
    })
    .await
}

pub(crate) fn key_of<M: Model + Serialize>(model: &M) -> Option<String> {
    record(model).get(M::META.key.name()).map(text)
}

pub(super) async fn log<R: Resource>(
    panel: &Panel,
    key: Option<String>,
    operation: &str,
    payload: Value,
) -> laravel::Result<()> {
    debug_assert!(panel.has_activity_log());
    crate::access::activity::record_ui(&R::slug(), key, operation, payload).await
}

/// The table with the signed-in user's saved views, when the panel has them and the table is a resource's own.
pub(super) async fn with_saved_views(
    table: Table,
    panel: &Panel,
    place: &Place,
    nest: Option<&Nest>,
    request: &Arc<Request>,
) -> laravel::Result<Table> {
    if !panel.has_saved_views() || nest.is_some() {
        return Ok(table);
    }
    crate::table::attach_saved_views(table, place.url.clone(), request).await
}

/// The resource's table at `place` with its record links, action endpoint, and default actions.
///
/// A scoped place lists only the parent's rows: it drops the filter on the foreign key, which every
/// row shares, and the header actions, which act on the whole resource.
pub(crate) fn resource_table<R: Resource>(place: &Place) -> Table {
    let url = place.url.clone();
    let record_url = {
        let url = url.clone();
        move |key: &str| {
            if R::has_view() {
                format!("{url}/{key}")
            } else {
                format!("{url}/{key}/edit")
            }
        }
    };
    let edit_url = {
        let url = url.clone();
        move |key: &str| format!("{url}/{key}/edit")
    };
    let view_url = {
        let url = url.clone();
        move |key: &str| format!("{url}/{key}")
    };
    let files_form = Arc::new(form_in::<R>(place));
    let delete_files = move |record: Map<String, Value>| -> BoxFuture<'static, laravel::Result<()>> {
        let form = Arc::clone(&files_form);
        Box::pin(async move { form.delete_files(&record).await })
    };
    let defaults: Vec<Action> = if R::has_view() {
        vec![ViewAction::make(), EditAction::make(), DeleteAction::make()]
    } else {
        vec![EditAction::make(), DeleteAction::make()]
    };
    let import_place = place.clone();
    let mut table = R::table(Table::make())
        .record_url(record_url)
        .actions_url(format!("{url}/actions"))
        .filter_options_url(format!("{url}/filter-options"))
        .default_actions(defaults, [DeleteBulkAction::make()])
        .map_actions(move |action| match action.builtin() {
            Some(Builtin::View) => action
                .record_url(view_url.clone())
                .authorize(|request, model: &R::Model| Box::pin(R::can_view(request, model))),
            Some(Builtin::Edit) => action
                .visible(|model: &R::Model| !crate::resource::trash::trashed_model(model))
                .record_url(edit_url.clone())
                .authorize(|request, model: &R::Model| Box::pin(R::can_update(request, model))),
            Some(Builtin::Delete) => action
                .visible(|model: &R::Model| !crate::resource::trash::trashed_model(model))
                .authorize(|request, model: &R::Model| Box::pin(R::can_delete(request, model)))
                .before_delete(delete_files.clone()),
            Some(Builtin::DeleteBulk) => action
                .visible(|model: &R::Model| !crate::resource::trash::trashed_model(model))
                .before_delete(delete_files.clone())
                .authorize(|request, model: &R::Model| Box::pin(R::can_delete(request, model)))
                .authorize_request(|request| Box::pin(R::can_delete_any(request))),
            Some(Builtin::Restore) => action
                .visible(|model: &R::Model| crate::resource::trash::trashed_model(model))
                .authorize(|request, model: &R::Model| Box::pin(R::can_restore(request, model))),
            Some(Builtin::RestoreBulk) => action
                .visible(|model: &R::Model| crate::resource::trash::trashed_model(model))
                .authorize(|request, model: &R::Model| Box::pin(R::can_restore(request, model)))
                .authorize_request(|request| Box::pin(R::can_restore_any(request))),
            Some(Builtin::ForceDelete) => action
                .visible(|model: &R::Model| crate::resource::trash::trashed_model(model))
                .before_delete(delete_files.clone())
                .authorize(|request, model: &R::Model| Box::pin(R::can_force_delete(request, model))),
            Some(Builtin::ForceDeleteBulk) => action
                .visible(|model: &R::Model| crate::resource::trash::trashed_model(model))
                .before_delete(delete_files.clone())
                .authorize(|request, model: &R::Model| Box::pin(R::can_force_delete(request, model)))
                .authorize_request(|request| Box::pin(R::can_force_delete_any(request))),
            Some(Builtin::Export | Builtin::ExportBulk) => action.for_resource(&R::slug()),
            Some(Builtin::Import) => crate::action::import::bind::<R>(action, &import_place),
            None => action,
        })
        .retain_actions(|action| R::has_view() || action.builtin() != Some(Builtin::View))
        .map_columns(|column| {
            if column.is_editable() {
                column.authorize_edit(|request, model: &R::Model| Box::pin(R::can_update(request, model)))
            } else {
                column
            }
        })
        .authorize_reorder(|request, model: &R::Model| Box::pin(R::can_update(request, model)))
        .default_record_labels(
            crate::i18n::lang::resource_label(R::slug(), R::label()).to_lowercase(),
            crate::i18n::lang::resource_plural(R::slug(), R::plural_label()).to_lowercase(),
        )
        .per_page_or(R::per_page());
    if let Some((foreign_key, value)) = &place.scope {
        table = table
            .where_eq(foreign_key, value.clone())
            .header_actions(Vec::<Action>::new());
        table.filters.retain(|filter| filter.name != *foreign_key);
        table
            .columns
            .retain(|column| !column.is_relationship() || column.name != *foreign_key);
    }
    table
}

pub(crate) async fn render(
    panel: &Panel,
    request: &Arc<Request>,
    component: &str,
    props: Value,
) -> laravel::Result<Page> {
    render_with(panel, request, component, props, Props::new()).await
}

/// Renders the page with `extra` props, such as deferred ones, next to the JSON `props`.
///
/// The shared `admin` prop (navigation, badges, user) is lazy, so partial reloads such as sorting or
/// paging a table do not compute it again.
pub(crate) async fn render_with(
    panel: &Panel,
    request: &Arc<Request>,
    component: &str,
    props: Value,
    extra: Props,
) -> laravel::Result<Page> {
    let mut props = props;
    crate::i18n::lang::localize(&mut props);
    if let Some(title) = props["title"].as_str() {
        head::merge(Head::new().title(title));
    }
    let mut page_props: Props = props
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    panel.shell(&mut page_props);
    let (panel, request) = (panel.clone(), Arc::clone(request));
    page_props.insert("admin", inertia::try_lazy(async move || panel.admin(&request).await));
    page_props.extend(extra);
    Ok(inertia::render(component, page_props))
}

/// The resource as the pages receive it; `createUrl` is null when the request may not create records.
pub(crate) async fn resource_json<R: Resource>(request: &Request, place: &Place) -> laravel::Result<Value> {
    Ok(json!({
        "slug": R::slug(),
        "label": R::label(),
        "pluralLabel": R::plural_label(),
        "indexUrl": place.url,
        "createUrl": R::can_create(request).await?.then(|| format!("{}/create", place.url)),
    }))
}

/// Turns a denied check into a 403.
pub(crate) fn allow(allowed: bool) -> laravel::Result<()> {
    if allowed { Ok(()) } else { Err(laravel::abort(403)) }
}

pub(super) fn done<R: Resource>(place: &Place, verb: &str) -> laravel::Result<Redirect> {
    Notification::make()
        .title(crate::i18n::lang::with_label(
            &format!("resource.{verb}"),
            &crate::i18n::lang::resource_label(R::slug(), R::label()),
        ))
        .success()
        .send()?;
    Ok(Redirect::to(place.url.clone()))
}

pub(super) async fn find_for_view<R: Resource>(key: &str, place: &Place) -> laravel::Result<R::Model> {
    let parsed: <R::Model as Model>::Key = serde_json::from_str(key)
        .or_else(|_| serde_json::from_value(Value::String(key.to_owned())))
        .map_err(|_| laravel::abort(404))?;
    let model = R::view_query(tenancy::query::<R::Model>())
        .find(parsed)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    if let Some((foreign_key, value)) = &place.scope
        && text(record(&model).get(foreign_key).unwrap_or(&Value::Null)) != text(value)
    {
        return Err(laravel::abort(404));
    }
    Ok(model)
}

/// Creates a record from the request's input as the create route does, and returns it with the form's values.
pub(crate) async fn create_with<R: Resource>(
    place: &Place,
    request: Request,
) -> laravel::Result<(R::Model, Map<String, Value>)> {
    allow(R::can_create(&request).await?)?;
    let mut request = request;
    tenancy::associate::<R::Model>(&mut request);
    let form = form_in::<R>(place);
    let (request, validated) = submit(&form, request, None::<R::Model>).await?;
    let values = validated.values;
    tenancy::guard_parent::<R::Model>(&request.parse()?).await?;
    let input = request.validate::<R::Input>().await?;
    let created = save(&form, &values, async || {
        let created = CreateBuilder::<R::Model>::new().fill(input).await?;
        if let Err(error) = tenancy::guard(&created) {
            __delete(created).await?;
            return Err(error);
        }
        Ok(created)
    })
    .await?;
    Ok((created, values))
}

pub(crate) enum Written {
    Checked,
    Created,
    Updated,
}

pub(crate) async fn write_row<R: Resource>(
    place: &Place,
    request: Request,
    existing: Option<R::Model>,
    write: bool,
) -> laravel::Result<Written> {
    let mut request = request;
    tenancy::associate::<R::Model>(&mut request);
    let form = form_in::<R>(place);
    if let Some(model) = &existing {
        let current = form.values(&record(model));
        request.transform_input(move |input| {
            for (name, value) in &current {
                input.entry(name.clone()).or_insert_with(|| value.clone());
            }
        });
    }
    let (request, validated) = submit(&form, request, existing.clone()).await?;
    let values = validated.values;
    tenancy::guard_parent::<R::Model>(&request.parse()?).await?;
    let input = request.validate::<R::Input>().await?;
    if !write {
        return Ok(Written::Checked);
    }
    match existing {
        Some(mut model) => {
            save(&form, &values, async move || {
                UpdateBuilder::new(&mut model).fill(input).await?;
                Ok(model)
            })
            .await?;
            Ok(Written::Updated)
        }
        None => {
            save(&form, &values, async || {
                let created = CreateBuilder::<R::Model>::new().fill(input).await?;
                if let Err(error) = tenancy::guard(&created) {
                    __delete(created).await?;
                    return Err(error);
                }
                Ok(created)
            })
            .await?;
            Ok(Written::Created)
        }
    }
}

pub(crate) const VERSION_FIELD: &str = "_version";

fn take_version(request: &mut Request) -> laravel::Result<Option<String>> {
    let submitted = request.parse::<Map<String, Value>>()?.remove(VERSION_FIELD);
    if submitted.is_some() {
        request.transform_input(|input| {
            input.remove(VERSION_FIELD);
        });
    }
    Ok(submitted.and_then(|version| version.as_str().map(str::to_owned)))
}

/// Updates the record `key` from the request's input as the update route does, and returns it with the
/// record as it was before when `snapshot` is set. With `patch`, the fields the request leaves out keep
/// the values the edit form shows.
pub(crate) async fn update_with<R: Resource>(
    place: &Place,
    request: Request,
    key: &str,
    patch: bool,
    snapshot: bool,
) -> laravel::Result<(R::Model, Option<Map<String, Value>>)> {
    let mut model = find::<R>(key, place).await?;
    allow(R::can_update(&request, &model).await? && !crate::resource::trash::trashed_model(&model))?;
    let mut request = request;
    tenancy::associate::<R::Model>(&mut request);
    let submitted = take_version(&mut request)?;
    let before = snapshot.then(|| record(&model));
    let form = form_in::<R>(place);
    if patch {
        let mut current = form.values(&record(&model));
        current.extend(form.relation_values(&model).await?);
        request.transform_input(move |input| {
            for (name, value) in &current {
                input.entry(name.clone()).or_insert_with(|| value.clone());
            }
        });
    }
    let (request, validated) = submit(&form, request, Some(model.clone())).await?;
    let values = validated.values;
    tenancy::guard_parent::<R::Model>(&request.parse()?).await?;
    let input = request.validate::<R::Input>().await?;
    if let Some(submitted) = submitted {
        let relations = form.relation_values(&model).await?;
        if submitted != crate::resource::version::of(&record(&model), &relations) {
            return Err(InvalidInput::new()
                .with(VERSION_FIELD, crate::i18n::lang::trans("resource.conflict"))
                .into());
        }
    }
    let updated = save(&form, &values, async move || {
        UpdateBuilder::new(&mut model).fill(input).await?;
        Ok(model)
    })
    .await?;
    Ok((updated, before))
}

/// Deletes the record `key` as the delete route does, and returns its key and fields when `snapshot` is set.
pub(crate) async fn destroy_with<R: Resource>(
    place: &Place,
    request: &Request,
    key: &str,
    snapshot: bool,
) -> laravel::Result<Option<(Option<String>, Map<String, Value>)>> {
    let model = find::<R>(key, place).await?;
    allow(R::can_delete(request, &model).await?)?;
    let snapshot = snapshot.then(|| (key_of(&model), record(&model)));
    if crate::resource::trash::soft_deletes::<R::Model>() {
        if crate::resource::trash::trashed_model(&model) {
            return Err(laravel::abort(404));
        }
        crate::resource::trash::trash(&model).await?;
        return Ok(snapshot);
    }
    form_in::<R>(place).delete_files(&record(&model)).await?;
    __delete(model).await?;
    Ok(snapshot)
}

/// The record `key` of the resource's own place, for the MCP tools.
pub(crate) async fn find_record<R: Resource>(key: &str, place: &Place) -> laravel::Result<R::Model> {
    find::<R>(key, place).await
}

/// The record `key`, or a 404 when it does not exist or, in a scoped place, belongs to another parent.
pub(super) async fn find<R: Resource>(key: &str, place: &Place) -> laravel::Result<R::Model> {
    let parsed: <R::Model as Model>::Key = serde_json::from_str(key)
        .or_else(|_| serde_json::from_value(Value::String(key.to_owned())))
        .map_err(|_| laravel::abort(404))?;
    let model = tenancy::query::<R::Model>()
        .find(parsed)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    if let Some((foreign_key, value)) = &place.scope
        && text(record(&model).get(foreign_key).unwrap_or(&Value::Null)) != text(value)
    {
        return Err(laravel::abort(404));
    }
    Ok(model)
}
