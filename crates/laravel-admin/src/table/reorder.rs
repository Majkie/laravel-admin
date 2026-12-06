//! Reorderable rows: the table's rows are ordered by an integer column the user can change by dragging.
//!
//! The browser posts the new order of the page's rows to the table's action endpoint as the action
//! `reorder`, with `{ "keys": [..] }`. The rows trade the positions the page's rows held, so rows of other
//! pages keep theirs, and the change is written with one `UPDATE`. Rows are looked up in the table's own
//! scope, which includes the tenant, and each must pass the checks of [`Table::reorderable`].

use std::any::{Any, TypeId};
use std::fmt;
use std::sync::Arc;

use laravel::db::{self, Direction, Values, sqlx::AssertSqlSafe};
use laravel::http::Request;
use laravel::model::Model;
use laravel::prelude::Redirect;
use serde::Serialize;
use serde_json::{Map, Value};

use super::Table;
use crate::action::load;
use crate::form::choice::{has_column, record, text};
use crate::resource::BoxFuture;

const MAX_ROWS: usize = 500;
const MAX_RENUMBERED: u64 = 5000;

type Check = Arc<dyn for<'a> Fn(&'a Request, &'a dyn Any) -> BoxFuture<'a, laravel::Result<bool>> + Send + Sync>;

#[derive(Clone)]
pub(super) struct Reorder {
    column: String,
    checks: Vec<Check>,
    model: Option<TypeId>,
}

impl fmt::Debug for Reorder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reorder").field("column", &self.column).finish()
    }
}

impl Table {
    /// Lets the user drag rows, or move them with the keyboard, to reorder them by `column`, an integer
    /// column the table is ordered by.
    ///
    /// ```ignore
    /// table.reorderable("sort_order")
    /// ```
    ///
    /// The table is ordered by the column, ascending, unless the user sorts by another. Reordering is
    /// offered only in that order, with no grouping. Panel resources require
    /// [`Resource::can_update`](crate::Resource::can_update) for every moved row. Give rows distinct values
    /// to keep their order across pages; rows that share one are renumbered from the smallest value.
    #[must_use]
    pub fn reorderable(mut self, column: impl Into<String>) -> Self {
        let column = column.into();
        self.default_sort
            .get_or_insert_with(|| (column.clone(), Direction::Asc));
        self.reorder = Some(Reorder {
            column,
            checks: Vec::new(),
            model: None,
        });
        self
    }

    /// Allows moving a row only when `check` resolves to true for it.
    pub(crate) fn authorize_reorder<M, F>(mut self, check: F) -> Self
    where
        M: Model,
        F: for<'a> Fn(&'a Request, &'a M) -> BoxFuture<'a, laravel::Result<bool>> + Send + Sync + 'static,
    {
        if let Some(reorder) = &mut self.reorder {
            reorder.model = Some(TypeId::of::<M>());
            reorder
                .checks
                .push(Arc::new(move |request, model| match model.downcast_ref::<M>() {
                    Some(model) => check(request, model),
                    None => Box::pin(async { Ok(false) }),
                }));
        }
        self
    }

    pub(super) fn reorder_data<M: Model>(
        &self,
        sort: Option<&super::Sort>,
        grouped: bool,
        url: Option<&str>,
    ) -> Option<ReorderData> {
        let reorder = self
            .reorder
            .as_ref()
            .filter(|reorder| has_column::<M>(&reorder.column))?;
        let ordered = sort.is_some_and(|sort| sort.column == reorder.column && sort.direction == Direction::Asc);
        Some(ReorderData {
            column: reorder.column.clone(),
            enabled: ordered && !grouped,
            url: url.map(|url| format!("{url}/reorder")),
        })
    }
}

/// Whether and how the browser may reorder the rows of the page.
#[derive(Debug, Serialize)]
pub struct ReorderData {
    pub column: String,
    pub enabled: bool,
    pub url: Option<String>,
}

/// Saves `{ "keys": [..] }`, the page's rows in their new order.
pub(super) async fn run<M: Model + Serialize>(table: &Table, request: &Arc<Request>) -> laravel::Result<Redirect> {
    let reorder = table
        .reorder
        .as_ref()
        .filter(|reorder| has_column::<M>(&reorder.column))
        .ok_or_else(|| laravel::abort(404))?;
    assert!(
        reorder.model.is_none_or(|bound| bound == TypeId::of::<M>()),
        "the table's reordering takes a different model than the table loads"
    );
    let input: Map<String, Value> = request.parse()?;
    let keys = match input.get("keys") {
        Some(Value::Array(keys)) if !keys.is_empty() && keys.len() <= MAX_ROWS => keys,
        _ => return Err(laravel::abort(422)),
    };
    let (models, wanted) = load::<M>(table, keys).await?;
    if wanted != keys.len() || models.len() != wanted {
        return Err(laravel::abort(422));
    }
    for model in &models {
        for check in &reorder.checks {
            if !check(request, model).await? {
                return Err(laravel::abort(403));
            }
        }
    }

    let key = M::META.key.name();
    let current: Vec<(String, Value, Option<i64>)> = models
        .iter()
        .map(|model| {
            let record = record(model);
            let id = record.get(key).cloned().unwrap_or(Value::Null);
            (text(&id), id, record.get(&reorder.column).and_then(Value::as_i64))
        })
        .collect();
    let order: Vec<String> = keys.iter().map(text).collect();
    let positions: Vec<Option<i64>> = current.iter().map(|(_, _, position)| *position).collect();
    let held = distinct(&positions);
    let shared = match &held {
        Some(slots) => {
            table
                .scoped_query::<M>()
                .filter(
                    db::col(&reorder.column).is_in(slots.clone())
                        & !db::col(key).is_in(
                            current
                                .iter()
                                .map(|(_, id, _)| crate::form::choice::to_db(id))
                                .collect::<Vec<_>>(),
                        ),
                )
                .count()
                .await?
                > 0
        }
        None => true,
    };
    let moves: Vec<(Value, i64)> = match held.filter(|_| !shared) {
        Some(slots) => order
            .iter()
            .zip(&slots)
            .filter_map(|(wanted, slot)| {
                let (_, id, position) = current.iter().find(|(name, _, _)| name == wanted)?;
                (*position != Some(*slot)).then_some((id.clone(), *slot))
            })
            .collect(),
        None => renumber::<M>(table, &reorder.column, &order).await?,
    };
    if moves.is_empty() {
        return Ok(Redirect::back());
    }
    let moves: Vec<(&Value, i64)> = moves.iter().map(|(id, position)| (id, *position)).collect();
    let case = case_of::<M>(&reorder.column, &moves)?;
    table
        .scoped_query::<M>()
        .filter(
            db::col(key).is_in(
                moves
                    .iter()
                    .map(|(id, _)| crate::form::choice::to_db(id))
                    .collect::<Vec<_>>(),
            ),
        )
        .update_values(Values::new().set(reorder.column.as_str(), case))
        .await?;
    Ok(Redirect::back())
}

/// The positions the page's rows hold, smallest first, when each has one and none repeats.
fn distinct(positions: &[Option<i64>]) -> Option<Vec<i64>> {
    let mut known: Vec<i64> = positions.iter().flatten().copied().collect();
    known.sort_unstable();
    (known.len() == positions.len() && known.windows(2).all(|pair| pair[0] != pair[1])).then_some(known)
}

/// Numbers every row of the table in order, with the page's rows in their new order where they stood,
/// and returns the rows whose number changes.
async fn renumber<M: Model + Serialize>(
    table: &Table,
    column: &str,
    order: &[String],
) -> laravel::Result<Vec<(Value, i64)>> {
    let key = M::META.key.name();
    let all = table
        .scoped_query::<M>()
        .order_by(db::col(column).asc())
        .order_by(db::col(key).asc())
        .limit(MAX_RENUMBERED + 1)
        .get()
        .await?;
    if all.len() as u64 > MAX_RENUMBERED {
        return Err(laravel::abort(422));
    }
    let rows: Vec<(String, Value, Option<i64>)> = all
        .iter()
        .map(|model| {
            let record = record(model);
            let id = record.get(key).cloned().unwrap_or(Value::Null);
            (text(&id), id, record.get(column).and_then(Value::as_i64))
        })
        .collect();
    let mut replacements = order.iter();
    let start = rows.iter().filter_map(|(_, _, position)| *position).min().unwrap_or(0);
    Ok(rows
        .iter()
        .enumerate()
        .filter_map(|(index, (name, id, _))| {
            let id = match order.contains(name) {
                true => {
                    let next = replacements.next()?;
                    rows.iter().find(|(candidate, _, _)| candidate == next)?.1.clone()
                }
                false => id.clone(),
            };
            let target = start + i64::try_from(index).ok()?;
            let held = rows.iter().find(|(_, held, _)| *held == id)?.2;
            (held != Some(target)).then_some((id, target))
        })
        .collect())
}

/// `CASE key WHEN k1 THEN p1 .. ELSE column END`, with every value written as the connection's escaped literal.
fn case_of<M: Model>(column: &str, moves: &[(&Value, i64)]) -> laravel::Result<db::Raw> {
    let connection = match M::META.connection {
        Some(name) => db::connection(name)?,
        None => db::default_connection()?,
    };
    let driver = connection.driver();
    let quote = |name: &str| match driver {
        db::Driver::MySql | db::Driver::MariaDb => format!("`{}`", name.replace('`', "``")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    };
    let mut sql = format!("CASE {}", quote(M::META.key.name()));
    for (id, position) in moves {
        let id = match id {
            Value::Number(number) if number.is_i64() => connection.escape(number.as_i64().unwrap_or_default())?,
            other => connection.escape(text(other))?,
        };
        sql.push_str(&format!(" WHEN {} THEN {position}", id.as_str()));
    }
    sql.push_str(&format!(" ELSE {} END", quote(column)));
    Ok(db::raw!(AssertSqlSafe(sql)))
}
