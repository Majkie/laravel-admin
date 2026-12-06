//! Running an action: loading the selected records, checking authorization, and calling the handler.

use std::collections::HashSet;
use std::sync::Arc;

use laravel::db::{Value as Db, col};
use laravel::http::Request;
use laravel::model::{__delete, Model};
use laravel::prelude::Redirect;
use laravel::task;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::Action;
use crate::ActionContext;
use crate::action::Behavior;
use crate::action::MAX_KEYS;
use crate::action::export;
use crate::action::import;
use crate::form::choice::{record, text, to_db};
use crate::form::state::FormState;
use crate::notification::{self};
use crate::resource::trash;
use crate::table::{Matching, Table};

/// How many records of a "select all matching" bulk action one batch loads.
const MATCHING_BATCH: u64 = 200;

/// How many records check an action's authorization at once.
const CONCURRENCY: usize = 4;

/// Runs the named action of `table` on the keys in the request. See [`Table::run_action`].
pub(crate) async fn run<M: Model + serde::Serialize>(
    table: &Table,
    name: &str,
    request: &Arc<Request>,
) -> laravel::Result<Redirect> {
    let input: Map<String, Value> = request.parse()?;
    let keys = match input.get("keys") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(keys)) => keys.clone(),
        Some(_) => return Err(laravel::abort(422)),
    };
    if keys.len() > MAX_KEYS {
        return Err(laravel::abort(422));
    }
    let matching = match input.get("matching") {
        None | Some(Value::Null) => None,
        Some(Value::Object(matching)) if keys.is_empty() => Some(Matching::from_json(matching)),
        Some(_) => return Err(laravel::abort(422)),
    };
    let targets = if matching.is_some() { 2 } else { keys.len() };
    let action = table.find_action(name, targets).ok_or_else(|| laravel::abort(404))?;
    assert!(
        action.bound_to::<M>(),
        "the action `{name}` takes a different model than the table loads"
    );
    if action.is_link() {
        return Err(laravel::abort(404));
    }
    if !action.permitted(request).await? {
        return Err(laravel::abort(403));
    }

    let data = match action.form_for(&table.columns) {
        Some(form) => {
            let data = match input.get("data") {
                Some(Value::Object(data)) => data.clone(),
                _ => Map::new(),
            };
            let state = FormState::new(Arc::clone(request), data);
            form.validate_state(&state).await?.values
        }
        None => Map::new(),
    };

    let cx = ActionContext::new(Arc::clone(request));
    let sort = input
        .get("sort")
        .and_then(Value::as_str)
        .filter(|sort| !sort.is_empty())
        .map(str::to_owned);
    if let Behavior::Export(config) = &action.behavior {
        let target = match (input.get("matching"), keys.is_empty()) {
            (Some(Value::Object(matching)), _) => export::Target::from_query(matching, sort),
            (_, true) => export::Target::from_query(
                input.get("query").and_then(Value::as_object).unwrap_or(&Map::new()),
                sort,
            ),
            _ => export::Target::Keys { keys, sort },
        };
        export::run::<M>(export::Run {
            table,
            config,
            cx: &cx,
            data,
            target,
        })
        .await?;
        return Ok(Redirect::back());
    }
    if let Behavior::Import(import) = &action.behavior {
        import::run(import, request, &cx, data).await?;
        return Ok(Redirect::back());
    }
    let trashed = matches!(action.behavior, Behavior::Restore | Behavior::ForceDelete);
    let (ran, total) = if let Some(matching) = matching {
        run_matching::<M>(table, action, request, &matching, data, &cx, trashed).await?
    } else if keys.is_empty() {
        match &action.behavior {
            Behavior::Header(handler) => handler(data, cx).await?,
            _ => return Err(laravel::abort(404)),
        }
        (0, 0)
    } else {
        let (models, wanted) = load_in::<M>(table, &keys, trashed).await?;
        let ran = run_on(action, request, models, data, &cx).await?;
        (ran, wanted)
    };
    if total > 0 && ran == 0 {
        return Err(laravel::abort(403));
    }

    if !notification::flashed() {
        let mut notification = action.notification(ran, &table.labels());
        if ran < total {
            notification = notification.skipped(total - ran, total);
        }
        notification.send()?;
    }
    if trashed
        && input.get("then").and_then(Value::as_str) == Some("index")
        && let Some(index) = table.index_url()
    {
        return Ok(Redirect::to(index));
    }
    Ok(Redirect::back())
}

/// Runs the action on the records that are visible and authorized for it and returns how many that was.
async fn run_on<M: Model + Serialize>(
    action: &Action,
    request: &Request,
    models: Vec<M>,
    data: Map<String, Value>,
    cx: &ActionContext,
) -> laravel::Result<usize> {
    let allowed = task::map(&models, CONCURRENCY, |model| async move {
        Ok::<_, laravel::Error>(action.is_visible_for(model) && action.permitted_for(request, model).await?)
    })
    .await?;
    let models: Vec<M> = models
        .into_iter()
        .zip(allowed)
        .filter_map(|(model, allowed)| allowed.then_some(model))
        .collect();
    let count = models.len();
    if count == 0 {
        return Ok(0);
    }
    match &action.behavior {
        Behavior::Records(handler) => handler(Box::new(models), data, cx.clone()).await?,
        Behavior::Delete => {
            for model in models {
                if trash::soft_deletes::<M>() {
                    trash::trash(&model).await?;
                    continue;
                }
                if let Some(hook) = &action.before_delete {
                    hook(record(&model)).await?;
                }
                __delete(model).await?;
            }
        }
        Behavior::Restore => {
            for model in &models {
                trash::restore(model).await?;
            }
        }
        Behavior::ForceDelete => {
            for model in models {
                if let Some(hook) = &action.before_delete {
                    hook(record(&model)).await?;
                }
                trash::force_delete(model).await?;
            }
        }
        _ => return Err(laravel::abort(404)),
    }
    Ok(count)
}

/// Runs the action on every row the search and filters match, in batches by key, and returns how many
/// rows ran and how many matched. Rows added while it runs are not part of it when their key is lower.
async fn run_matching<M: Model + serde::Serialize>(
    table: &Table,
    action: &Action,
    request: &Request,
    matching: &Matching,
    data: Map<String, Value>,
    cx: &ActionContext,
    trashed: bool,
) -> laravel::Result<(usize, usize)> {
    let query = if trashed {
        table.matching_trashed_query::<M>(matching).await?
    } else {
        table.matching_query::<M>(matching).await?
    };
    let key = M::META.key.name();
    let (mut ran, mut total) = (0, 0);
    let mut after: Option<Value> = None;
    loop {
        let mut batch = query.clone().order_by(M::META.key.asc()).limit(MATCHING_BATCH);
        if let Some(after) = &after {
            batch = batch.filter(col(key).gt(to_db(after)));
        }
        let models: Vec<M> = batch.get().await?;
        let Some(last) = models.last() else { break };
        after = record(last).get(key).cloned();
        let full = models.len() as u64 == MATCHING_BATCH;
        total += models.len();
        ran += run_on(action, request, models, data.clone(), cx).await?;
        if !full || after.is_none() {
            break;
        }
    }
    if total == 0 {
        return Err(laravel::abort(404));
    }
    Ok((ran, total))
}

/// The table's records with these keys, loaded with one query, and how many distinct keys were asked
/// for. A key that has no record is left out, so the caller reports it as skipped; a malformed key, or
/// keys none of which exist, is a 404.
pub(crate) async fn load<M: Model + serde::Serialize>(
    table: &Table,
    keys: &[Value],
) -> laravel::Result<(Vec<M>, usize)> {
    load_in::<M>(table, keys, false).await
}

async fn load_in<M: Model + serde::Serialize>(
    table: &Table,
    keys: &[Value],
    trashed: bool,
) -> laravel::Result<(Vec<M>, usize)> {
    let mut wanted: Vec<Db<'static>> = Vec::new();
    let mut seen = HashSet::new();
    for key in keys {
        let key = canonical_key::<M>(key).ok_or_else(|| laravel::abort(404))?;
        if seen.insert(text(&key)) {
            wanted.push(to_db(&key));
        }
    }
    let rows = if trashed {
        table.trashed_only::<M>(table.base_query::<M>())
    } else {
        table.scoped_query::<M>()
    };
    let models = rows.filter(col(M::META.key.name()).is_in(wanted)).get().await?;
    if models.is_empty() {
        return Err(laravel::abort(404));
    }
    Ok((models, seen.len()))
}

/// The key as the model's key type serializes it, so `"3"` and `3` both find row 3 of an integer key.
fn canonical_key<M: Model>(key: &Value) -> Option<Value> {
    let key: M::Key = serde_json::from_value(key.clone()).ok().or_else(|| match key {
        Value::String(key) => serde_json::from_str(key)
            .or_else(|_| serde_json::from_value(Value::String(key.clone())))
            .ok(),
        _ => None,
    })?;
    serde_json::to_value(key).ok()
}
