//! Grouped tables: rows of the same value of one column sit together under a header row.
//!
//! The database does the grouping. Rows are ordered by the group column ahead of the table's sort, so a
//! group's rows are contiguous on every page and paging and sorting keep working, and each group's size
//! and summary come from the same aggregate statement as the footer; see [`Summarize`](super::Summarize).
//! Cursor-paginated tables are not grouped.

use laravel::db::{Builder, Direction, col};
use laravel::model::Model;
use serde::Serialize;
use serde_json::{Map, Value};

use super::summaries::{Aggregates, GroupScope};
use super::{Row, Table};
use crate::form::choice::{has_column, text};
use crate::support::text::humanize;

#[derive(Debug, Clone, Default)]
pub(super) struct Grouping {
    default: Option<String>,
    options: Vec<String>,
}

impl Table {
    /// Groups the rows by `column` unless the user picks another grouping or none.
    ///
    /// ```ignore
    /// table.group_by("status")
    /// ```
    #[must_use]
    pub fn group_by(mut self, column: impl Into<String>) -> Self {
        assert!(
            !self.cursor_pagination,
            "a table cannot be grouped and cursor-paginated: cursor pages have no stable groups"
        );
        self.grouping.default = Some(column.into());
        self
    }

    /// Lets the user choose the column to group by from a "Group by" menu.
    ///
    /// ```ignore
    /// table.groupable(["status", "author_id"]).group_by("status")
    /// ```
    #[must_use]
    pub fn groupable<C: Into<String>>(mut self, columns: impl IntoIterator<Item = C>) -> Self {
        assert!(
            !self.cursor_pagination,
            "a table cannot be grouped and cursor-paginated: cursor pages have no stable groups"
        );
        self.grouping.options = columns.into_iter().map(Into::into).collect();
        self
    }

    pub(super) fn has_grouping(&self) -> bool {
        self.grouping.default.is_some() || !self.grouping.options.is_empty()
    }

    fn group_options<M: Model>(&self) -> Vec<&str> {
        let mut options: Vec<&str> = self.grouping.options.iter().map(String::as_str).collect();
        if let Some(default) = self.grouping.default.as_deref().filter(|_| !options.is_empty())
            && !options.contains(&default)
        {
            options.insert(0, default);
        }
        options.retain(|column| has_column::<M>(column));
        options
    }

    /// The column the rows are grouped by: the requested one when it is offered, else the default.
    pub(super) fn active_group<M: Model>(&self, requested: Option<&str>) -> Option<String> {
        let selectable = self.group_options::<M>();
        let default = self
            .grouping
            .default
            .as_deref()
            .filter(|column| has_column::<M>(column));
        match requested {
            Some("none") if !selectable.is_empty() => None,
            Some(requested) if selectable.contains(&requested) => Some(requested.to_owned()),
            _ => default.map(str::to_owned),
        }
    }

    pub(super) fn order_by_group<M: Model>(&self, query: Builder<M>, column: &str) -> Builder<M> {
        let query = match self.order::<M>(column, Direction::Asc) {
            Some(order) => query.order_by(order),
            None => query,
        };
        match self
            .columns
            .iter()
            .any(|candidate| candidate.name == column && candidate.parents.is_some())
        {
            true => query.order_by(col(column).asc()),
            false => query,
        }
    }

    pub(super) fn group_scope<'a>(column: &str, records: impl Iterator<Item = &'a Map<String, Value>>) -> GroupScope {
        let mut values: Vec<Value> = Vec::new();
        let mut has_null = false;
        for value in records.map(|record| record.get(column).unwrap_or(&Value::Null)) {
            if value.is_null() {
                has_null = true;
            } else if !values.contains(value) {
                values.push(value.clone());
            }
        }
        GroupScope {
            column: column.to_owned(),
            values,
            has_null,
        }
    }

    pub(super) fn grouping_data<M: Model>(
        &self,
        param: &str,
        active: Option<&str>,
        rows: &[Row],
        mut aggregates: Aggregates,
    ) -> Option<GroupingData> {
        let options = self.group_options::<M>();
        if active.is_none() && options.is_empty() {
            return None;
        }
        let label = |column: &str| {
            self.columns
                .iter()
                .find(|candidate| candidate.name == column)
                .map_or_else(|| humanize(column), |candidate| candidate.label.clone())
        };
        let mut groups: Vec<GroupData> = Vec::new();
        for row in rows {
            let (Some(key), Some(column)) = (&row.group, active) else {
                continue;
            };
            if groups.iter().any(|group| &group.key == key) {
                continue;
            }
            let found = aggregates.groups.remove(key).unwrap_or_default();
            groups.push(GroupData {
                key: key.clone(),
                value: row.values.get(column).cloned().unwrap_or(Value::Null),
                count: found.count,
                summary: found.summary,
            });
        }
        Some(GroupingData {
            param: param.to_owned(),
            options: options
                .into_iter()
                .map(|column| GroupOption {
                    value: column.to_owned(),
                    label: label(column),
                })
                .collect(),
            active: active.map(str::to_owned),
            column: active.map(label),
            groups,
        })
    }
}

/// The key rows of one group share: the value as text, and an empty one for NULL.
pub(super) fn key(value: &Value) -> String {
    match value {
        Value::Bool(flag) => u8::from(*flag).to_string(),
        other => text(other),
    }
}

/// What the table sends about its grouping: the menu, the active column, and the groups of the page.
#[derive(Debug, Serialize)]
pub struct GroupingData {
    pub param: String,
    pub options: Vec<GroupOption>,
    pub active: Option<String>,
    pub column: Option<String>,
    pub groups: Vec<GroupData>,
}

#[derive(Debug, Serialize)]
pub struct GroupOption {
    pub value: String,
    pub label: String,
}

/// One group of the page: how many rows it has in all, and its summary row.
#[derive(Debug, Serialize)]
pub struct GroupData {
    pub key: String,
    pub value: Value,
    pub count: u64,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub summary: Map<String, Value>,
}
