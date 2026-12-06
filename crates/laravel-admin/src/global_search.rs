use std::sync::Arc;

use laravel::db::{self, Builder, Condition, col};
use laravel::http::{Json, Request};
use laravel::model::Model;
use laravel::task;
use serde::Serialize;
use serde_json::Value;

use crate::form::choice::{has_column, record, text, to_db};
use crate::panel::{Entry, Panel};
use crate::resource::Resource;
use crate::table::Table;
use crate::tenancy;

const CONCURRENCY: usize = 8;
const DEFAULT_LIMIT: u64 = 5;
const BATCH_FACTOR: u64 = 3;
const MIN_BATCH: u64 = 10;
const MAX_BATCHES: usize = 5;
const MAX_TERM: usize = 100;
const DETAIL_LENGTH: usize = 80;
const DETAIL_COUNT: usize = 2;
const TITLE_ATTRIBUTES: [&str; 4] = ["title", "name", "label", "email"];

type Title<M> = Arc<dyn Fn(&M) -> String + Send + Sync>;
type Details<M> = Arc<dyn Fn(&M) -> Vec<(String, String)> + Send + Sync>;
type Scope<M> = Arc<dyn Fn(Builder<M>) -> Builder<M> + Send + Sync>;

#[derive(Clone)]
pub struct GlobalSearch<M: Model> {
    attributes: Option<Vec<String>>,
    limit: u64,
    enabled: bool,
    title: Option<Title<M>>,
    details: Option<Details<M>>,
    scope: Option<Scope<M>>,
}

impl<M: Model> GlobalSearch<M> {
    #[must_use]
    pub fn make() -> Self {
        Self {
            attributes: None,
            limit: DEFAULT_LIMIT,
            enabled: true,
            title: None,
            details: None,
            scope: None,
        }
    }

    #[must_use]
    pub fn attributes<S: Into<String>>(mut self, attributes: impl IntoIterator<Item = S>) -> Self {
        self.attributes = Some(attributes.into_iter().map(Into::into).collect());
        self
    }

    #[must_use]
    pub fn limit(mut self, limit: u64) -> Self {
        self.limit = limit.clamp(1, 25);
        self
    }

    #[must_use]
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    #[must_use]
    pub fn title_using(mut self, title: impl Fn(&M) -> String + Send + Sync + 'static) -> Self {
        self.title = Some(Arc::new(title));
        self
    }

    #[must_use]
    pub fn details_using<L: Into<String>, V: Into<String>>(
        mut self,
        details: impl Fn(&M) -> Vec<(L, V)> + Send + Sync + 'static,
    ) -> Self {
        self.details = Some(Arc::new(move |model| {
            details(model)
                .into_iter()
                .map(|(label, value)| (label.into(), value.into()))
                .collect()
        }));
        self
    }

    #[must_use]
    pub fn scope_using(mut self, scope: impl Fn(Builder<M>) -> Builder<M> + Send + Sync + 'static) -> Self {
        self.scope = Some(Arc::new(scope));
        self
    }

    async fn condition(&self, table: &Table, term: &str) -> laravel::Result<Option<Condition>> {
        let mut conditions = Vec::new();
        match &self.attributes {
            Some(attributes) => conditions.extend(
                attributes
                    .iter()
                    .filter(|attribute| has_column::<M>(attribute))
                    .map(|attribute| col(attribute.as_str()).contains(term)),
            ),
            None => {
                conditions.extend(table.search_condition::<M>(term).await?);
                let searched: Vec<String> = table
                    .searchable_columns::<M>()
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect();
                conditions.extend(
                    title_attribute::<M>()
                        .filter(|attribute| !searched.iter().any(|name| name == attribute))
                        .map(|attribute| col(attribute).contains(term)),
                );
            }
        }
        Ok((!conditions.is_empty()).then(|| db::any(conditions)))
    }
}

fn title_attribute<M: Model>() -> Option<&'static str> {
    TITLE_ATTRIBUTES
        .into_iter()
        .find(|attribute| has_column::<M>(attribute))
}

#[derive(Debug, Serialize)]
pub(crate) struct Detail {
    label: String,
    value: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Hit {
    key: String,
    title: String,
    details: Vec<Detail>,
    url: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Group {
    resource: String,
    label: String,
    icon: Option<String>,
    results: Vec<Hit>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Results {
    query: String,
    groups: Vec<Group>,
}

pub(crate) fn term_of(request: &Request) -> String {
    let query = request.uri().query().unwrap_or_default();
    let term = form_urlencoded::parse(query.as_bytes())
        .find(|(name, _)| name == "q")
        .map(|(_, value)| value.trim().chars().take(MAX_TERM).collect::<String>());
    term.unwrap_or_default()
}

pub(crate) async fn search<R: Resource>(
    panel: &Panel,
    request: &Request,
    term: &str,
) -> laravel::Result<Option<Group>> {
    let config = R::global_search(GlobalSearch::make());
    if !config.enabled || !R::can_view_any(request).await? {
        return Ok(None);
    }
    let table = R::table(Table::make());
    let Some(condition) = config.condition(&table, term).await? else {
        return Ok(None);
    };
    let base = panel.resource_url::<R>();
    let details = table.searchable_columns::<R::Model>();
    let key_name = R::Model::META.key.name();
    let batch = (config.limit * BATCH_FACTOR).max(MIN_BATCH);
    let mut results = Vec::new();
    let mut after: Option<Value> = None;
    for _ in 0..MAX_BATCHES {
        let mut query = tenancy::query::<R::Model>()
            .filter(condition.clone())
            .order_by(R::Model::META.key.desc())
            .limit(batch);
        if let Some(scope) = &config.scope {
            query = scope(query);
        }
        if let Some(after) = &after {
            query = query.filter(col(key_name).lt(to_db(after)));
        }
        let models = query.get().await?;
        let fetched = models.len() as u64;
        after = models.last().and_then(|model| record(model).get(key_name).cloned());
        for model in models {
            if results.len() as u64 >= config.limit {
                break;
            }
            if !R::can_view(request, &model).await? {
                continue;
            }
            let record = record(&model);
            let key = text(record.get(key_name).unwrap_or(&Value::Null));
            let url = if R::has_view() {
                format!("{base}/{key}")
            } else if R::can_update(request, &model).await? {
                format!("{base}/{key}/edit")
            } else {
                continue;
            };
            let title = config
                .title
                .as_ref()
                .map_or_else(|| R::record_title(&model), |title| title(&model));
            let details = match &config.details {
                Some(details) => details(&model),
                None => default_details(&record, &details, title_attribute::<R::Model>()),
            };
            results.push(Hit {
                key,
                title,
                details: details
                    .into_iter()
                    .map(|(label, value)| Detail { label, value })
                    .collect(),
                url,
            });
        }
        if results.len() as u64 >= config.limit || fetched < batch || after.is_none() {
            break;
        }
    }
    Ok((!results.is_empty()).then(|| Group {
        resource: R::slug(),
        label: R::plural_label(),
        icon: R::navigation_icon(),
        results,
    }))
}

fn default_details(
    record: &serde_json::Map<String, Value>,
    columns: &[(String, String)],
    title: Option<&str>,
) -> Vec<(String, String)> {
    columns
        .iter()
        .filter(|(name, _)| Some(name.as_str()) != title)
        .filter_map(|(name, label)| {
            let value = match record.get(name)? {
                Value::String(value) if !value.is_empty() => value.clone(),
                Value::Number(number) => number.to_string(),
                _ => return None,
            };
            let value: String = value.chars().take(DETAIL_LENGTH).collect();
            Some((label.clone(), value))
        })
        .take(DETAIL_COUNT)
        .collect()
}

pub(crate) async fn run(panel: &Panel, request: Request) -> laravel::Result<Json<Results>> {
    let term = term_of(&request);
    if term.is_empty() {
        return Ok(Json(Results {
            query: term,
            groups: Vec::new(),
        }));
    }
    let resources: Vec<_> = panel
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            Entry::Resource(resource) => Some(Arc::clone(resource)),
            Entry::Page(_) => None,
        })
        .collect();
    let groups = task::map(resources, CONCURRENCY, |resource| {
        let (request, term) = (&request, &term);
        async move { resource.global_search(panel, request, term).await }
    })
    .await?;
    Ok(Json(Results {
        query: term,
        groups: groups.into_iter().flatten().collect(),
    }))
}
