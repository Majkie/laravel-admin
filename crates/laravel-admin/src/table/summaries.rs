//! Column summaries: a footer row of totals under the table.
//!
//! `TextColumn::make("votes").summarize(Summarize::Sum)` adds the value to the footer for the rows of the
//! page and for every row the search and filters match. All of it is one `UNION ALL` statement over the
//! filtered query, with an arm for the whole query, an arm for the page's keys, and, when the table is
//! grouped, an arm that groups the same query by the active group column.

use std::collections::HashMap;

use laravel::db::{self, AnyRow, Builder, Decode, Expr, FromRow, Selection, col};
use laravel::model::Model;
use laravel::numeric::Decimal;
use serde::Serialize;
use serde_json::{Map, Number, Value};

use super::{Column, Table};
use crate::form::choice::{has_column, to_db};

/// What a column's footer cell shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Summarize {
    Sum,
    Average,
    Min,
    Max,
    Count,
}

impl Summarize {
    fn expr(self, column: &str) -> Expr {
        match self {
            Self::Sum => col(column).sum(),
            Self::Average => col(column).avg(),
            Self::Min => col(column).min(),
            Self::Max => col(column).max(),
            Self::Count => col(column).count(),
        }
    }
}

impl Column {
    /// Shows the column's [`Summarize`] value in the table's footer, for the page and for every matching row.
    #[must_use]
    pub fn summarize(mut self, summary: Summarize) -> Self {
        self.summary = Some(summary);
        self
    }
}

/// The footer rows, by column name: one for the rows of the page and one for every row that matches.
#[derive(Debug, Serialize)]
pub struct SummaryData {
    pub page: Map<String, Value>,
    pub total: Map<String, Value>,
}

/// The group column of the active grouping and the groups the page shows.
pub(super) struct GroupScope {
    pub column: String,
    pub values: Vec<Value>,
    pub has_null: bool,
}

#[derive(Debug, Default)]
pub(super) struct GroupAggregate {
    pub count: u64,
    pub summary: Map<String, Value>,
}

#[derive(Default)]
pub(super) struct Aggregates {
    pub summary: Option<SummaryData>,
    pub groups: HashMap<String, GroupAggregate>,
}

impl Table {
    fn summarized<M: Model>(&self) -> Vec<(&Column, Summarize)> {
        self.columns
            .iter()
            .filter(|column| column.parents.is_none() && column.counts.is_none() && column.related.is_none())
            .filter(|column| has_column::<M>(&column.name))
            .filter_map(|column| Some((column, column.summary?)))
            .collect()
    }

    /// Aggregates `base`, the table's query narrowed by search and filters, in one statement: nothing when
    /// the table summarizes no column and is not grouped.
    pub(super) async fn aggregate<M: Model>(
        &self,
        base: Builder<M>,
        page_keys: &[Value],
        group: Option<&GroupScope>,
    ) -> laravel::Result<Aggregates> {
        let summarized = self.summarized::<M>();
        if summarized.is_empty() && group.is_none() {
            return Ok(Aggregates::default());
        }
        let group_column = group.map(|group| group.column.as_str());
        let mut arms = Vec::new();
        if !summarized.is_empty() {
            arms.push(arm(base.clone(), Scope::Total, None, &summarized));
            let keys: Vec<_> = page_keys.iter().map(to_db).collect();
            let page = base.clone().filter(col(M::META.key.name()).is_in(keys));
            arms.push(arm(page, Scope::Page, None, &summarized));
        }
        if let Some(group) = group {
            arms.push(arm(
                base.filter(page_groups(group)).group_by([col(&group.column)]),
                Scope::Group,
                group_column,
                &summarized,
            ));
        }
        let rows = match arms.len() {
            1 => arms.remove(0).get::<Cells>().await?,
            _ => db::union_all(arms).get::<Cells>().await?,
        };

        let width = summarized.len();
        let mut aggregates = Aggregates::default();
        let (mut page, mut total) = (Map::new(), Map::new());
        for Cells(cells) in rows {
            let [scope, key, count, values @ ..] = cells.as_slice() else {
                continue;
            };
            let named = |into: &mut Map<String, Value>| {
                for ((column, _), value) in summarized.iter().zip(values.iter().take(width)) {
                    into.insert(column.name.clone(), value.clone());
                }
            };
            match scope.as_str() {
                Some("total") => named(&mut total),
                Some("page") => named(&mut page),
                _ => {
                    let mut summary = Map::new();
                    named(&mut summary);
                    aggregates.groups.insert(
                        super::grouping::key(key),
                        GroupAggregate {
                            count: count.as_u64().unwrap_or_default(),
                            summary,
                        },
                    );
                }
            }
        }
        if !summarized.is_empty() {
            aggregates.summary = Some(SummaryData { page, total });
        }
        Ok(aggregates)
    }
}

fn page_groups(group: &GroupScope) -> db::Condition {
    let values: Vec<_> = group.values.iter().map(to_db).collect();
    let listed = col(&group.column).is_in(values);
    if group.has_null {
        listed | col(&group.column).is_null()
    } else {
        listed
    }
}

#[derive(Clone, Copy)]
enum Scope {
    Total,
    Page,
    Group,
}

fn arm<M: Model>(query: Builder<M>, scope: Scope, group: Option<&str>, summarized: &[(&Column, Summarize)]) -> Builder {
    let label = match scope {
        Scope::Total => db::raw!("'total'"),
        Scope::Page => db::raw!("'page'"),
        Scope::Group => db::raw!("'group'"),
    };
    let mut selections: Vec<Selection> = vec![
        match group {
            Some(column) => col(column).alias("group_key"),
            None => db::raw!("null").alias("group_key"),
        },
        col("*").count().alias("group_count"),
    ];
    for (index, (column, summary)) in summarized.iter().enumerate() {
        selections.push(summary.expr(&column.name).alias(format!("summary_{index}")));
    }
    query.select_column(label).add_select(selections)
}

/// One row of an aggregate query, each cell as the JSON value it holds.
struct Cells(Vec<Value>);

impl FromRow for Cells {
    fn from_row(row: &AnyRow) -> laravel::Result<Self> {
        (0..row.len())
            .map(|index| Cell::decode(row, index).map(|cell| cell.0))
            .collect::<laravel::Result<_>>()
            .map(Self)
    }
}

struct Cell(Value);

impl Decode for Cell {
    const NULLABLE: bool = true;

    fn decode(row: &AnyRow, index: usize) -> laravel::Result<Self> {
        if let Ok(number) = Option::<i64>::decode(row, index) {
            return Ok(Self(number.map_or(Value::Null, Value::from)));
        }
        if let Ok(number) = Option::<f64>::decode(row, index) {
            return Ok(Self(
                number.and_then(Number::from_f64).map_or(Value::Null, Value::Number),
            ));
        }
        if let Ok(label) = Option::<String>::decode(row, index) {
            return Ok(Self(label.map_or(Value::Null, Value::String)));
        }
        let decimal = Option::<Decimal>::decode(row, index)?;
        Ok(Self(
            decimal
                .and_then(|decimal| decimal.to_string().parse::<f64>().ok())
                .and_then(Number::from_f64)
                .map_or(Value::Null, Value::Number),
        ))
    }
}
