mod build;
pub(crate) mod download;
mod job;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use laravel::db::{Builder, Value as Db, col};
use laravel::model::Model;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::action::{Action, ActionContext};
use crate::form::choice::to_db;
use crate::form::{CheckboxList, Form, Select};
use crate::panel::Panel;
use crate::table::{Column, Matching, Table};

pub(crate) use build::{csv_chunk, fail};
pub use job::ExportJob;
pub(crate) use job::{perform, run};

const DEFAULT_QUEUE_ABOVE: u64 = 1000;
const DEFAULT_CHUNK: u64 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Csv,
    Xlsx,
}

impl ExportFormat {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Csv => "CSV",
            Self::Xlsx => "Excel (XLSX)",
        }
    }

    fn parse(slug: &str) -> Option<Self> {
        [Self::Csv, Self::Xlsx]
            .into_iter()
            .find(|format| format.extension() == slug)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Config {
    pub bulk: bool,
    pub label: String,
    pub formats: Vec<ExportFormat>,
    pub queue_above: u64,
    pub file_name: Option<String>,
    pub chunk: u64,
    pub lifetime: Duration,
    pub resource: Option<String>,
}

impl Config {
    pub fn form(&self, columns: &[Column]) -> Form {
        let columns: Vec<&Column> = columns.iter().filter(|column| column.export.enabled).collect();
        let mut form = Form::make();
        if self.formats.len() > 1 {
            form = form.field(
                Select::make("format")
                    .required()
                    .options(self.formats.iter().map(|format| (format.extension(), format.label())))
                    .default(self.formats[0].extension()),
            );
        }
        form.field(
            CheckboxList::make("columns")
                .label("Columns")
                .options(columns.iter().map(|column| (column.name.clone(), column.label.clone())))
                .default(columns.iter().map(|column| column.name.clone()).collect::<Vec<_>>()),
        )
    }

    pub fn choices(&self, data: &Map<String, Value>) -> (ExportFormat, Vec<String>) {
        let format = data
            .get("format")
            .and_then(Value::as_str)
            .and_then(ExportFormat::parse)
            .filter(|format| self.formats.contains(format))
            .unwrap_or(self.formats[0]);
        let columns = data
            .get("columns")
            .and_then(Value::as_array)
            .map(|columns| columns.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        (format, columns)
    }

    pub fn download_name(&self, table: &Table, extension: &str) -> String {
        let base = self.file_name.clone().unwrap_or_else(|| {
            let plural = table.labels().plural.replace(' ', "-");
            format!("{plural}-{}", laravel::time::today())
        });
        format!("{base}.{extension}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) enum Target {
    Query {
        search: Option<String>,
        filters: BTreeMap<String, String>,
        view: Option<String>,
        sort: Option<String>,
    },
    Keys {
        keys: Vec<Value>,
        sort: Option<String>,
    },
}

impl Target {
    pub fn from_query(input: &Map<String, Value>, sort: Option<String>) -> Self {
        let text = |value: &Value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        Self::Query {
            search: input.get("search").and_then(Value::as_str).map(str::to_owned),
            filters: match input.get("filters") {
                Some(Value::Object(filters)) => filters
                    .iter()
                    .filter(|(_, value)| !value.is_null())
                    .map(|(name, value)| (name.clone(), text(value)))
                    .collect(),
                _ => BTreeMap::new(),
            },
            view: input.get("view").and_then(Value::as_str).map(str::to_owned),
            sort,
        }
    }

    pub fn sort(&self) -> Option<&str> {
        match self {
            Self::Query { sort, .. } | Self::Keys { sort, .. } => sort.as_deref(),
        }
    }

    pub async fn query<M: Model>(&self, table: &Table) -> laravel::Result<Builder<M>> {
        match self {
            Self::Query {
                search, filters, view, ..
            } => {
                let mut input = Map::new();
                if let Some(search) = search {
                    input.insert("search".into(), Value::String(search.clone()));
                }
                input.insert(
                    "filters".into(),
                    Value::Object(
                        filters
                            .iter()
                            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                            .collect(),
                    ),
                );
                if let Some(view) = view {
                    input.insert("view".into(), Value::String(view.clone()));
                }
                table.matching_query::<M>(&Matching::from_json(&input)).await
            }
            Self::Keys { keys, .. } => {
                let wanted: Vec<Db<'static>> = keys.iter().map(to_db).collect();
                Ok(table.scoped_query::<M>().filter(col(M::META.key.name()).is_in(wanted)))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportAction(Config);

impl ExportAction {
    #[must_use]
    pub fn make() -> Self {
        Self(Config {
            bulk: false,
            label: "Export".into(),
            formats: vec![ExportFormat::Csv, ExportFormat::Xlsx],
            queue_above: DEFAULT_QUEUE_ABOVE,
            file_name: None,
            chunk: DEFAULT_CHUNK,
            lifetime: Duration::from_secs(24 * 60 * 60),
            resource: None,
        })
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.0.label = label.into();
        self
    }

    #[must_use]
    pub fn formats(mut self, formats: impl IntoIterator<Item = ExportFormat>) -> Self {
        let formats: Vec<_> = formats.into_iter().collect();
        if !formats.is_empty() {
            self.0.formats = formats;
        }
        self
    }

    #[must_use]
    pub fn queue_above(mut self, rows: u64) -> Self {
        self.0.queue_above = rows;
        self
    }

    #[must_use]
    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.0.file_name = Some(name.into());
        self
    }

    #[must_use]
    pub fn expires_after(mut self, lifetime: Duration) -> Self {
        self.0.lifetime = lifetime;
        self
    }

    #[must_use]
    pub fn chunk_size(mut self, rows: u64) -> Self {
        self.0.chunk = rows.max(1);
        self
    }
}

impl From<ExportAction> for Action {
    fn from(export: ExportAction) -> Self {
        Action::exporting(export.0)
    }
}

pub struct ExportBulkAction;

impl ExportBulkAction {
    pub fn make() -> ExportAction {
        let mut export = ExportAction::make();
        export.0.bulk = true;
        export.0.label = "Export selected".into();
        export
    }
}

pub(crate) struct Run<'a> {
    pub table: &'a Table,
    pub config: &'a Config,
    pub cx: &'a ActionContext,
    pub data: Map<String, Value>,
    pub target: Target,
}

pub(crate) async fn panel() -> laravel::Result<Arc<Panel>> {
    crate::panel::registry::current().await
}
