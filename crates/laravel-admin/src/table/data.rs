use std::collections::BTreeMap;

use laravel::pagination::Paginator;
use serde::Serialize;
use serde_json::{Map, Value};

use super::columns::{Column, is_false};
use crate::action::{ActionData, RowAction};
use crate::form::choice::Choice;
use crate::table::GroupingData;
use crate::table::ReorderData;
use crate::table::SummaryData;
use crate::table::ViewsData;
use crate::table::inline::CellMeta;

/// A table for the current request, ready to serialize for the frontend.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableData {
    pub columns: Vec<Column>,
    pub filters: Vec<FilterData>,
    pub searchable: bool,
    pub search: Option<String>,
    pub sort: Option<SortData>,
    pub params: Params,
    pub rows: Rows,
    /// Row actions; each row lists the ones visible for it in `Row::actions`.
    pub actions: Vec<ActionData>,
    pub bulk_actions: Vec<ActionData>,
    pub header_actions: Vec<ActionData>,
    pub actions_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grouping: Option<GroupingData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summaries: Option<SummaryData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reorder: Option<ReorderData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub views: Option<ViewsData>,
}

/// The page of rows: numbered pages by default, or a cursor page after [`Table::cursor_paginate`].
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Rows {
    Offset(Paginator<Row>),
    Cursor(CursorRows),
}

impl Rows {
    /// How many rows match across all pages, or none for a cursor page, which never counts them.
    pub fn total(&self) -> Option<u64> {
        match self {
            Self::Offset(page) => Some(page.total()),
            Self::Cursor(_) => None,
        }
    }

    pub fn items(&self) -> &[Row] {
        match self {
            Self::Offset(page) => page.items(),
            Self::Cursor(page) => &page.data,
        }
    }
}

/// A page of a cursor-paginated table, serialized with `mode: "cursor"` and no totals.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CursorRows {
    pub mode: &'static str,
    pub data: Vec<Row>,
    pub per_page: u64,
    /// Opaque; the `cursor` parameter of the next page, or null on the last page.
    pub next_cursor: Option<String>,
    pub prev_cursor: Option<String>,
    /// The current URL with the cursor of the next or previous page.
    pub next_url: Option<String>,
    pub prev_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub key: String,
    pub values: Map<String, Value>,
    /// The group the row belongs to, when the table is grouped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub url: Option<String>,
    pub actions: Vec<RowAction>,
    /// The names of the bulk actions that are visible and authorized for this row, so the bulk bar
    /// can tell which of the selected rows an action would skip.
    #[serde(rename = "bulkActions")]
    pub bulk_actions: Vec<String>,
    /// What this row adds to its cells, by column name: `disabled` for an editable cell the request may not
    /// change, and the `description` and `url` the column computed.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub meta: BTreeMap<String, CellMeta>,
    #[serde(skip_serializing_if = "is_false")]
    pub trashed: bool,
}

#[derive(Debug, Serialize)]
pub struct SortData {
    pub column: String,
    pub direction: &'static str,
}

/// The names of the query parameters the table reads.
#[derive(Debug, Serialize)]
pub struct Params {
    pub search: String,
    pub sort: String,
    pub filters: String,
    pub page: String,
    pub cursor: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub view: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterData {
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// What the control needs besides `options`: date presets, or the fields of a query builder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<Value>,
    pub name: String,
    pub label: String,
    /// Every option, or for a searchable filter only the applied one.
    pub options: Vec<Choice>,
    pub value: Option<String>,
    /// True when the control fetches options from `options_url` as the user types.
    pub searchable: bool,
    pub options_url: Option<String>,
}
