use std::any::TypeId;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use laravel::db::Direction;
use laravel::http::Request;
use serde_json::{Map, Value, json};

use super::config::Mcp;
use super::schema;
use crate::action::{Builtin, Placement};
use crate::form::Form;
use crate::form::choice::{pick, record};
use crate::live::Op;
use crate::panel::Panel;
use crate::resource::{
    BoxFuture, Handle, Place, Resource, allow, create_with, destroy_with, find_record, key_of, related, resource_form,
    resource_table, update_with,
};
use crate::table::{Rows, Table};
use crate::tenancy;

pub(crate) struct Written {
    pub key: Option<String>,
    pub record: Value,
    pub payload: Value,
}

pub(crate) trait Operations: Send + Sync {
    fn config(&self) -> Mcp;
    fn schema(&self, panel: &Panel) -> Arc<Value>;
    fn describe<'a>(&'a self, panel: &'a Panel, request: &'a Request) -> BoxFuture<'a, laravel::Result<Value>>;
    fn list<'a>(&'a self, panel: &'a Panel, request: Request) -> BoxFuture<'a, laravel::Result<Value>>;
    fn get<'a>(&'a self, panel: &'a Panel, request: Request, key: &'a str) -> BoxFuture<'a, laravel::Result<Value>>;
    fn create<'a>(&'a self, panel: &'a Panel, request: Request) -> BoxFuture<'a, laravel::Result<Written>>;
    fn update<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        key: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Written>>;
    fn delete<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        key: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Written>>;
    fn run_action<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        name: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Vec<String>>>;
    fn relate<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        key: &'a str,
        relation: &'a str,
        name: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Vec<String>>>;
}

type Cache = Mutex<HashMap<(TypeId, Option<String>), Arc<Value>>>;

static SCHEMAS: LazyLock<Cache> = LazyLock::new(Mutex::default);

fn cached<R: Resource>(panel: &Panel) -> Arc<Value> {
    let key = (TypeId::of::<R>(), tenancy::hidden_column::<R::Model>());
    if let Some(found) = SCHEMAS.lock().unwrap_or_else(PoisonError::into_inner).get(&key) {
        return Arc::clone(found);
    }
    let built = Arc::new(build_schema::<R>(panel));
    SCHEMAS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key, Arc::clone(&built));
    built
}

fn build_schema<R: Resource>(panel: &Panel) -> Value {
    let place = Place::top::<R>(panel);
    let config = R::mcp(Mcp::default());
    let form = resource_form::<R>(&place);
    let table = resource_table::<R>(&place);
    json!({
        "resource": R::slug(),
        "label": R::label(),
        "pluralLabel": R::plural_label(),
        "description": config.about(),
        "operations": config.operations(),
        "fields": schema::describe_fields(&form),
        "createSchema": schema::object_schema(&form, false),
        "updateSchema": schema::object_schema(&form, true),
        "list": list_schema(&table),
        "actions": action_schemas(&table, &config),
        "relations": R::relations().iter().map(|relation| json!({
            "name": relation.slug(),
            "label": relation.heading(),
            "kind": if relation.is_many_to_many() { "belongs_to_many" } else { "has_many" },
            "attachable": relation.is_many_to_many() && !relation.is_read_only(),
        })).collect::<Vec<_>>(),
    })
}

fn list_schema(table: &Table) -> Value {
    let sortable: Vec<&str> = table
        .columns
        .iter()
        .filter(|column| column.sortable)
        .map(|column| column.name.as_str())
        .collect();
    let default_sort = table
        .sort_default()
        .map(|(column, direction)| format!("{}{column}", if direction == Direction::Desc { "-" } else { "" }));
    json!({
        "columns": table.columns.iter().map(|column| json!({
            "name": column.name,
            "label": column.label,
            "type": column.kind,
            "sortable": column.sortable,
            "searchable": column.searchable,
        })).collect::<Vec<_>>(),
        "filters": table.filters.iter().map(|filter| {
            let mut described = json!({
                "name": filter.name,
                "label": filter.label,
                "type": filter.kind_name(),
            });
            if !filter.options.is_empty() {
                described["options"] = json!(filter.options);
            }
            if let Some(config) = filter.kind_config() {
                described["config"] = config;
            }
            if let Some(related) = filter.related_table() {
                described["relatedTable"] = related.into();
            }
            described
        }).collect::<Vec<_>>(),
        "searchable": table.is_searchable(),
        "sortable": sortable,
        "defaultSort": default_sort,
        "pagination": if table.is_cursor_paginated() { "cursor" } else { "offset" },
        "perPage": table.page_size(),
    })
}

fn action_schemas(table: &Table, config: &Mcp) -> Vec<Value> {
    table
        .placed_actions()
        .into_iter()
        .filter_map(|(placement, action)| {
            let info = action.info();
            let trash = matches!(
                info.builtin,
                Some(Builtin::Restore | Builtin::RestoreBulk | Builtin::ForceDelete | Builtin::ForceDeleteBulk)
            );
            if info.link || (info.builtin.is_some() && !trash) {
                return None;
            }
            let (scope, operation) = match placement {
                Placement::Row => ("row", super::config::Operation::RunAction),
                Placement::Header => ("header", super::config::Operation::RunAction),
                Placement::Bulk => ("bulk", super::config::Operation::RunBulkAction),
            };
            let available = config.allows(operation) && (!info.destructive || config.allows_destructive_actions());
            Some(json!({
                "name": info.name,
                "label": info.label,
                "scope": scope,
                "tool": if placement == Placement::Bulk { "run_bulk_action" } else { "run_action" },
                "description": info.description,
                "destructive": info.destructive,
                "requiresConfirmation": info.confirmation,
                "available": available,
                "input": info.form.map(|form| schema::object_schema(form, false)),
                "fields": info.form.map(schema::describe_fields),
            }))
        })
        .collect()
}

fn shape_row(row: &crate::table::Row) -> Value {
    let named = |name: &str| row.actions.iter().any(|action| action.name == name);
    let actions: Vec<&str> = row
        .actions
        .iter()
        .filter(|action| action.url.is_none() && !matches!(action.name.as_str(), "view" | "edit" | "delete"))
        .map(|action| action.name.as_str())
        .collect();
    json!({
        "key": row.key,
        "values": row.values,
        "canUpdate": named("edit"),
        "canDelete": named("delete"),
        "actions": actions,
        "trashed": row.trashed,
        "bulkActions": row.bulk_actions.iter().filter(|name| !matches!(name.as_str(), "delete_bulk" | "export_bulk")).collect::<Vec<_>>(),
    })
}

fn shape_page(rows: &Rows) -> Value {
    match rows {
        Rows::Offset(page) => {
            let meta = serde_json::to_value(page).unwrap_or_default();
            json!({
                "mode": "offset",
                "page": meta.get("current_page"),
                "perPage": meta.get("per_page"),
                "total": page.total(),
                "lastPage": page.last_page(),
                "hasMore": page.has_more_pages(),
            })
        }
        Rows::Cursor(page) => json!({
            "mode": "cursor",
            "perPage": page.per_page,
            "nextCursor": page.next_cursor,
            "previousCursor": page.prev_cursor,
        }),
    }
}

fn shown<R: Resource>(model: &R::Model, form: &Form, table: &Table, relations: Map<String, Value>) -> Value {
    let attributes = record(model);
    let mut values = form.values(&attributes);
    values.extend(pick(
        &attributes,
        table.columns.iter().map(|column| column.name.as_str()),
    ));
    let version = crate::resource::version::of(&attributes, &relations);
    values.extend(relations);
    json!({
        "key": key_of(model),
        "title": R::record_title(model),
        "version": version,
        "values": values,
    })
}

impl<R: Resource> Operations for Handle<R> {
    fn config(&self) -> Mcp {
        R::mcp(Mcp::default())
    }

    fn schema(&self, panel: &Panel) -> Arc<Value> {
        cached::<R>(panel)
    }

    fn describe<'a>(&'a self, panel: &'a Panel, request: &'a Request) -> BoxFuture<'a, laravel::Result<Value>> {
        Box::pin(async move {
            allow(R::can_view_any(request).await?)?;
            let mut described = (*cached::<R>(panel)).clone();
            described["permissions"] = json!({ "create": R::can_create(request).await? });
            Ok(described)
        })
    }

    fn list<'a>(&'a self, panel: &'a Panel, request: Request) -> BoxFuture<'a, laravel::Result<Value>> {
        Box::pin(async move {
            allow(R::can_view_any(&request).await?)?;
            let mut table = resource_table::<R>(&Place::top::<R>(panel));
            for column in &mut table.columns {
                column.summary = None;
            }
            let data = table.load::<R::Model>(&request).await?;
            Ok(json!({
                "resource": R::slug(),
                "rows": data.rows.items().iter().map(shape_row).collect::<Vec<_>>(),
                "pagination": shape_page(&data.rows),
                "search": data.search,
                "sort": data.sort,
                "filters": data.filters.iter().filter(|filter| filter.value.is_some()).map(|filter| (filter.name.clone(), filter.value.clone())).collect::<HashMap<_, _>>(),
            }))
        })
    }

    fn get<'a>(&'a self, panel: &'a Panel, request: Request, key: &'a str) -> BoxFuture<'a, laravel::Result<Value>> {
        Box::pin(async move {
            allow(R::can_view_any(&request).await?)?;
            let place = Place::top::<R>(panel);
            let model = find_record::<R>(key, &place).await?;
            allow(R::can_view(&request, &model).await?)?;
            let form = resource_form::<R>(&place);
            let table = R::table(Table::make());
            let relations = form.relation_values(&model).await?;
            let mut shown = shown::<R>(&model, &form, &table, relations);
            shown["canUpdate"] = R::can_update(&request, &model).await?.into();
            shown["canDelete"] = R::can_delete(&request, &model).await?.into();
            Ok(shown)
        })
    }

    fn create<'a>(&'a self, panel: &'a Panel, request: Request) -> BoxFuture<'a, laravel::Result<Written>> {
        Box::pin(async move {
            let place = Place::top::<R>(panel);
            let (created, values) = create_with::<R>(&place, request).await?;
            crate::live::record::<R>(panel, Op::Created, &created).await;
            let form = resource_form::<R>(&place);
            let relations = form.relation_values(&created).await?;
            Ok(Written {
                key: key_of(&created),
                record: shown::<R>(&created, &form, &R::table(Table::make()), relations),
                payload: Value::Object(values),
            })
        })
    }

    fn update<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        key: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Written>> {
        Box::pin(async move {
            let place = Place::top::<R>(panel);
            let (updated, before) = update_with::<R>(&place, request, key, true, true).await?;
            crate::live::record::<R>(panel, Op::Updated, &updated).await;
            let form = resource_form::<R>(&place);
            let relations = form.relation_values(&updated).await?;
            Ok(Written {
                key: key_of(&updated),
                record: shown::<R>(&updated, &form, &R::table(Table::make()), relations),
                payload: crate::access::activity::changes(&before.unwrap_or_default(), &record(&updated)),
            })
        })
    }

    fn delete<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        key: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Written>> {
        Box::pin(async move {
            let place = Place::top::<R>(panel);
            let snapshot = destroy_with::<R>(&place, &request, key, true).await?;
            crate::live::changed::<R>(panel, Op::Deleted, Some(key)).await;
            let (key, snapshot) = snapshot.unwrap_or_default();
            Ok(Written {
                key,
                record: Value::Null,
                payload: json!({ "record": snapshot }),
            })
        })
    }

    fn run_action<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        name: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Vec<String>>> {
        Box::pin(async move {
            allow(R::can_view_any(&request).await?)?;
            let request = Arc::new(request);
            let _ = resource_table::<R>(&Place::top::<R>(panel))
                .run_action::<R::Model>(name, &request)
                .await?;
            crate::live::changed::<R>(panel, Op::Changed, None).await;
            Ok(crate::notification::flashed_messages())
        })
    }

    fn relate<'a>(
        &'a self,
        panel: &'a Panel,
        request: Request,
        key: &'a str,
        relation: &'a str,
        name: &'a str,
    ) -> BoxFuture<'a, laravel::Result<Vec<String>>> {
        Box::pin(async move {
            let request = Arc::new(request);
            let (relation, owner) = related::<R>(panel, &request, key, relation, None).await?;
            let _ = relation.run_action(panel, &request, &owner, name).await?;
            crate::live::relation_changed::<R>(panel, &relation, key).await;
            Ok(crate::notification::flashed_messages())
        })
    }
}
