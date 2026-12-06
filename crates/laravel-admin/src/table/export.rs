use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use laravel::db::Builder;
use laravel::model::Model;
use laravel::task;
use serde::Serialize;
use serde_json::Value;

use super::{Column, Loaded, Table};
use crate::form::choice::record;
use crate::table::cursor;

type Format = Arc<dyn Fn(&Value) -> Value + Send + Sync>;

#[derive(Clone)]
pub(crate) struct ColumnExport {
    pub enabled: bool,
    format: Option<Format>,
}

impl Default for ColumnExport {
    fn default() -> Self {
        Self {
            enabled: true,
            format: None,
        }
    }
}

impl fmt::Debug for ColumnExport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ColumnExport")
            .field("enabled", &self.enabled)
            .finish_non_exhaustive()
    }
}

impl Column {
    #[must_use]
    pub fn exportable(mut self, exportable: bool) -> Self {
        self.export.enabled = exportable;
        self
    }

    #[must_use]
    pub fn export_using<T: Into<Value>>(mut self, format: impl Fn(&Value) -> T + Send + Sync + 'static) -> Self {
        self.export.format = Some(Arc::new(move |value| format(value).into()));
        self
    }

    pub(crate) fn export_value(&self, value: Option<&Value>) -> Value {
        let value = value.unwrap_or(&Value::Null);
        match &self.export.format {
            Some(format) => format(value),
            None => plain(value),
        }
    }
}

fn plain(value: &Value) -> Value {
    match value {
        Value::Bool(flag) => Value::String(if *flag { "Yes" } else { "No" }.to_owned()),
        Value::Array(items) => Value::String(
            items
                .iter()
                .map(|item| match plain(item) {
                    Value::String(text) => text,
                    other => other.to_string(),
                })
                .collect::<Vec<_>>()
                .join(", "),
        ),
        Value::Object(_) => Value::String(value.to_string()),
        other => other.clone(),
    }
}

impl Table {
    pub(crate) fn exportable_columns(&self) -> Vec<&Column> {
        self.columns.iter().filter(|column| column.export.enabled).collect()
    }

    pub(crate) fn export_headers(&self, names: &[String]) -> Vec<String> {
        self.chosen_columns(names)
            .into_iter()
            .map(|column| column.label.clone())
            .collect()
    }

    fn chosen_columns(&self, names: &[String]) -> Vec<&Column> {
        let exportable = self.exportable_columns();
        if names.is_empty() {
            return exportable;
        }
        exportable
            .into_iter()
            .filter(|column| names.contains(&column.name))
            .collect()
    }

    pub(crate) fn export_pages<M: Model + Serialize>(
        &self,
        query: Builder<M>,
        sort: Option<&str>,
        names: &[String],
        per_page: u64,
    ) -> ExportPages<'_, M> {
        let by = self.applied_sort::<M>(sort).and_then(|sort| {
            let by = self.sort_by::<M>(&sort.column)?;
            Some(cursor::Sort {
                expr: by.expr,
                direction: sort.direction,
                nullable: by.nullable,
            })
        });
        ExportPages {
            table: self,
            columns: self.chosen_columns(names),
            query,
            by,
            per_page,
            next: None,
            done: false,
        }
    }
}

pub(crate) struct ExportPages<'a, M: Model> {
    table: &'a Table,
    columns: Vec<&'a Column>,
    query: Builder<M>,
    by: Option<cursor::Sort>,
    per_page: u64,
    next: Option<String>,
    done: bool,
}

impl<M: Model + Serialize> ExportPages<'_, M> {
    pub(crate) async fn next_rows(&mut self) -> laravel::Result<Option<Vec<Vec<Value>>>> {
        if self.done {
            return Ok(None);
        }
        let key = M::META.key.name();
        let page = cursor::fetch(
            self.query.clone(),
            self.by.as_ref(),
            self.per_page,
            self.next.as_deref(),
        )
        .await?;
        if page.items.is_empty() {
            self.done = true;
            return Ok(None);
        }
        let prepared: Vec<Loaded> = page
            .items
            .iter()
            .map(|model| Loaded {
                record: record(model),
                actions: Vec::new(),
                bulk_actions: Vec::new(),
                editable: false,
                meta: BTreeMap::new(),
            })
            .collect();
        let table = self.table;
        let (labels, counts, related) = task::try_join!(
            table.relationship_labels(&prepared),
            table.child_counts(&prepared, key),
            table.related_labels(&prepared, key),
        )?;
        let rows = prepared
            .iter()
            .map(|loaded| {
                let values = table.values(&loaded.record, &labels, &counts, &related, key);
                self.columns
                    .iter()
                    .map(|column| column.export_value(values.get(&column.name)))
                    .collect()
            })
            .collect();
        match page.next {
            Some(cursor) => self.next = Some(cursor),
            None => self.done = true,
        }
        Ok(Some(rows))
    }
}
