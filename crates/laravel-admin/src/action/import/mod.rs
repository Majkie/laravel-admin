mod form;
mod job;
mod read;

use std::collections::BTreeMap;
use std::sync::Arc;

use laravel::axum::body::Body;
use laravel::axum::http::{self, HeaderValue, Method, header};
use laravel::db::col;
use laravel::http::Request;
use laravel::model::Model;
use laravel::storage;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::action::export::fail;
use crate::action::{Action, ActionContext};
use crate::form::choice::to_db;
use crate::form::{Field, Form};
use crate::notification::Notification;
use crate::resource::{BoxFuture, Place, Resource, Written, resource_form, write_row};
use crate::support::text::humanize;
use crate::tenancy;

pub use job::ImportJob;
pub(crate) use job::{perform, status};

pub(crate) const DIRECTORY: &str = "admin-imports";
pub(crate) const DISK: &str = "local";
const DEFAULT_CHUNK: u64 = 200;
const DEFAULT_MAX_ROWS: u64 = 50_000;

#[derive(Debug, Clone)]
pub struct ImportColumn {
    name: String,
    label: Option<String>,
    required: Option<bool>,
    example: Option<String>,
    aliases: Vec<String>,
}

impl ImportColumn {
    #[must_use]
    pub fn make(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: None,
            required: None,
            example: None,
            aliases: Vec::new(),
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    #[must_use]
    pub fn required(mut self) -> Self {
        self.required = Some(true);
        self
    }

    #[must_use]
    pub fn optional(mut self) -> Self {
        self.required = Some(false);
        self
    }

    #[must_use]
    pub fn example(mut self, example: impl Into<String>) -> Self {
        self.example = Some(example.into());
        self
    }

    #[must_use]
    pub fn guess<S: Into<String>>(mut self, headers: impl IntoIterator<Item = S>) -> Self {
        self.aliases.extend(headers.into_iter().map(Into::into));
        self
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Config {
    label: String,
    columns: Option<Vec<ImportColumn>>,
    update_by: Option<String>,
    chunk: u64,
    max_rows: u64,
}

#[derive(Debug, Clone)]
pub struct ImportAction(Config);

impl ImportAction {
    #[must_use]
    pub fn make() -> Self {
        Self(Config {
            label: "Import".into(),
            columns: None,
            update_by: None,
            chunk: DEFAULT_CHUNK,
            max_rows: DEFAULT_MAX_ROWS,
        })
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.0.label = label.into();
        self
    }

    #[must_use]
    pub fn columns(mut self, columns: impl IntoIterator<Item = ImportColumn>) -> Self {
        self.0.columns = Some(columns.into_iter().collect());
        self
    }

    #[must_use]
    pub fn update_by(mut self, column: impl Into<String>) -> Self {
        self.0.update_by = Some(column.into());
        self
    }

    #[must_use]
    pub fn chunk_size(mut self, rows: u64) -> Self {
        self.0.chunk = rows.max(1);
        self
    }

    #[must_use]
    pub fn max_rows(mut self, rows: u64) -> Self {
        self.0.max_rows = rows.max(1);
        self
    }
}

impl From<ImportAction> for Action {
    fn from(import: ImportAction) -> Self {
        Action::importing(Import {
            config: import.0,
            bound: None,
        })
    }
}

#[derive(Clone)]
pub(crate) struct Import {
    config: Config,
    bound: Option<Arc<Bound>>,
}

impl std::fmt::Debug for Import {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Import").finish_non_exhaustive()
    }
}

impl Import {
    pub fn label(&self) -> &str {
        &self.config.label
    }

    fn bound(&self) -> laravel::Result<&Arc<Bound>> {
        self.bound.as_ref().ok_or_else(|| laravel::abort(404))
    }
}

#[derive(Debug, Clone)]
enum Cast {
    Text,
    Number,
    Bool,
    Choice(Vec<(Value, String)>),
}

#[derive(Debug, Clone)]
pub(crate) struct Resolved {
    pub name: String,
    pub label: String,
    pub required: bool,
    pub example: Option<String>,
    aliases: Vec<String>,
    cast: Cast,
}

pub(crate) enum Outcome {
    Valid { update: bool },
    Created,
    Updated,
    Invalid(String),
}

type RowFn = Arc<
    dyn Fn(Map<String, Value>, Option<(String, Value)>, bool) -> BoxFuture<'static, laravel::Result<Outcome>>
        + Send
        + Sync,
>;

pub(crate) struct Bound {
    pub resource: String,
    pub columns: Vec<Resolved>,
    pub update_by: Option<String>,
    pub chunk: u64,
    pub max_rows: u64,
    row: RowFn,
}

const SKIPPED: [&str; 9] = [
    "file-upload",
    "image-upload",
    "multiselect",
    "checkbox-list",
    "repeater",
    "key-value",
    "placeholder",
    "tags",
    "toggle-buttons",
];

fn cast_of(field: &Field) -> Cast {
    match field.kind.as_str() {
        "number" => Cast::Number,
        "toggle" | "checkbox" => Cast::Bool,
        "select" | "radio" => {
            let options: Vec<(Value, String)> = field
                .props
                .get("options")
                .and_then(Value::as_array)
                .map(|options| {
                    options
                        .iter()
                        .filter_map(|option| {
                            Some((option.get("value")?.clone(), option.get("label")?.as_str()?.to_owned()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            if options.is_empty() {
                Cast::Text
            } else {
                Cast::Choice(options)
            }
        }
        _ => Cast::Text,
    }
}

fn resolve(config: &Config, form: &Form) -> Vec<Resolved> {
    let importable = |field: &&Field| !SKIPPED.contains(&field.kind.as_str()) && !field.hidden;
    let described = |name: &str| form.fields.iter().filter(importable).find(|field| field.name == name);
    match &config.columns {
        Some(columns) => columns
            .iter()
            .map(|column| {
                let field = described(&column.name);
                Resolved {
                    name: column.name.clone(),
                    label: column
                        .label
                        .clone()
                        .or_else(|| field.map(|field| field.label.clone()))
                        .unwrap_or_else(|| humanize(&column.name)),
                    required: column
                        .required
                        .unwrap_or_else(|| field.is_some_and(|field| field.required)),
                    example: column.example.clone(),
                    aliases: column.aliases.clone(),
                    cast: field.map_or(Cast::Text, cast_of),
                }
            })
            .collect(),
        None => form
            .fields
            .iter()
            .filter(importable)
            .map(|field| Resolved {
                name: field.name.clone(),
                label: field.label.clone(),
                required: field.required,
                example: None,
                aliases: Vec::new(),
                cast: cast_of(field),
            })
            .collect(),
    }
}

fn simplify(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

impl Resolved {
    pub fn guess<'a>(&self, headers: &'a [String]) -> Option<&'a String> {
        let wanted: Vec<String> = [self.name.as_str(), self.label.as_str()]
            .into_iter()
            .chain(self.aliases.iter().map(String::as_str))
            .map(simplify)
            .collect();
        headers.iter().find(|header| wanted.contains(&simplify(header)))
    }

    fn cast(&self, cell: &str) -> Option<Value> {
        let cell = cell.trim();
        if cell.is_empty() {
            return None;
        }
        Some(match &self.cast {
            Cast::Text => Value::String(cell.to_owned()),
            Cast::Number => cell
                .parse::<i64>()
                .map(Value::from)
                .or_else(|_| cell.parse::<f64>().map(Value::from))
                .unwrap_or_else(|_| Value::String(cell.to_owned())),
            Cast::Bool => match cell.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "y" | "on" => Value::Bool(true),
                "0" | "false" | "no" | "n" | "off" => Value::Bool(false),
                _ => Value::String(cell.to_owned()),
            },
            Cast::Choice(options) => options
                .iter()
                .find(|(value, label)| {
                    let value = match value {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    };
                    value.eq_ignore_ascii_case(cell) || label.eq_ignore_ascii_case(cell)
                })
                .map_or_else(|| Value::String(cell.to_owned()), |(value, _)| value.clone()),
        })
    }
}

pub(crate) type Mapping = BTreeMap<String, String>;

pub(crate) fn guessed(bound: &Bound, headers: &[String]) -> Mapping {
    bound
        .columns
        .iter()
        .map(|column| (column.name.clone(), column.guess(headers).cloned().unwrap_or_default()))
        .collect()
}

impl Bound {
    pub fn values(&self, mapping: &Mapping, headers: &[String], row: &[String]) -> Map<String, Value> {
        let mut values = Map::new();
        for column in &self.columns {
            let Some(header) = mapping.get(&column.name).filter(|header| !header.is_empty()) else {
                continue;
            };
            let Some(index) = headers.iter().position(|candidate| candidate == header) else {
                continue;
            };
            if let Some(value) = row.get(index).and_then(|cell| column.cast(cell)) {
                values.insert(column.name.clone(), value);
            }
        }
        values
    }

    pub async fn check(&self, values: Map<String, Value>, update: bool, write: bool) -> laravel::Result<Outcome> {
        let key = self
            .update_by
            .as_ref()
            .filter(|_| update)
            .and_then(|column| Some((column.clone(), values.get(column)?.clone())));
        (self.row)(values, key, write).await
    }
}

fn invalid(field: &str, message: impl Into<String>) -> laravel::Error {
    laravel::validation::InvalidInput::new().with(field, message).into()
}

async fn request_with(values: Map<String, Value>) -> laravel::Result<Request> {
    let mut http = http::Request::new(Body::from(serde_json::to_vec(&Value::Object(values)).map_err(fail)?));
    *http.method_mut() = Method::POST;
    http.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    let mut request = Request::from_http(http);
    request.load_input().await?;
    Ok(request)
}

fn messages(invalid: &laravel::validation::InvalidInput) -> String {
    invalid
        .errors()
        .values()
        .flatten()
        .cloned()
        .collect::<Vec<_>>()
        .join(" ")
}

async fn process_row<R: Resource>(
    place: &Place,
    values: Map<String, Value>,
    key: Option<(String, Value)>,
    write: bool,
) -> laravel::Result<Outcome> {
    let existing = match key {
        Some((column, value))
            if <R::Model as Model>::META
                .columns
                .iter()
                .any(|stored| stored.name == column) =>
        {
            tenancy::query::<R::Model>()
                .filter(col(column).eq(to_db(&value)))
                .first()
                .await?
        }
        _ => None,
    };
    let update = existing.is_some();
    let request = request_with(values).await?;
    match write_row::<R>(place, request, existing, write).await {
        Ok(Written::Checked) => Ok(Outcome::Valid { update }),
        Ok(Written::Created) => Ok(Outcome::Created),
        Ok(Written::Updated) => Ok(Outcome::Updated),
        Err(error) => match error.downcast_ref::<laravel::validation::InvalidInput>() {
            Some(invalid) => Ok(Outcome::Invalid(messages(invalid))),
            None => Err(error),
        },
    }
}

pub(crate) fn bind<R: Resource>(action: Action, place: &Place) -> Action {
    let Some(import) = action.imported().map(|import| (**import).clone()) else {
        return action;
    };
    let form = resource_form::<R>(place);
    let columns = resolve(&import.config, &form);
    let row_place = place.clone();
    let bound = Arc::new(Bound {
        resource: R::slug(),
        columns,
        update_by: import.config.update_by.clone(),
        chunk: import.config.chunk,
        max_rows: import.config.max_rows,
        row: Arc::new(move |values, key, write| {
            let place = row_place.clone();
            Box::pin(async move { process_row::<R>(&place, values, key, write).await })
        }),
    });
    let wizard = form::wizard(&bound);
    action
        .authorize_request(|request| Box::pin(R::can_create(request)))
        .with_import(
            Import {
                config: import.config,
                bound: Some(bound),
            },
            wizard,
        )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Options {
    pub mapping: Mapping,
    pub headers: Vec<String>,
    pub update: bool,
}

pub(crate) async fn run(
    import: &Import,
    _request: &Arc<Request>,
    cx: &ActionContext,
    data: Map<String, Value>,
) -> laravel::Result<()> {
    let bound = import.bound()?;
    let path = data
        .get("file")
        .and_then(Value::as_str)
        .filter(|path| path.starts_with(&format!("{DIRECTORY}/")) && !path.contains(".."))
        .ok_or_else(|| laravel::abort(422))?
        .to_owned();
    let disk = storage::disk(DISK)?;
    let bytes = disk.get(&path).await?;
    let kind = read::Kind::of(&path);
    let headers = read::headers(&bytes, kind)?;
    let mapping: Mapping = bound
        .columns
        .iter()
        .map(|column| {
            let header = data
                .get(&format!("map_{}", column.name))
                .and_then(Value::as_str)
                .unwrap_or_default();
            (column.name.clone(), header.to_owned())
        })
        .collect();
    let total = read::count(&bytes, kind)?;
    if total == 0 {
        return Err(invalid("file", crate::i18n::lang::trans("import.no_rows")));
    }
    if total > bound.max_rows {
        return Err(invalid(
            "file",
            crate::i18n::lang::trans_with("import.too_many_rows", [("total", total), ("max", bound.max_rows)]),
        ));
    }
    let update = data.get("update_existing").and_then(Value::as_bool).unwrap_or(false);
    let user = cx.user().await?.and_then(|user| user.id);
    let id = job::start(
        &crate::uploads::current_panel(),
        &bound.resource,
        user,
        &path,
        Options {
            mapping,
            headers,
            update,
        },
        total,
    )
    .await?;
    ImportJob {
        panel: crate::uploads::current_panel(),
        import: id,
        offset: 0,
    }
    .dispatch()
    .await?;
    let panel = crate::action::export::panel().await?;
    laravel::inertia::flash("import", json!({ "url": format!("{}/-/imports/{id}", panel.prefix()) }))?;
    Notification::make()
        .title("Import started")
        .body(crate::i18n::lang::trans_with("import.rows_started", [("total", total)]))
        .info()
        .send()
}
