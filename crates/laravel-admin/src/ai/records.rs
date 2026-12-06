use std::sync::Arc;

use laravel::axum::extract::Request;
use laravel::http::{IntoResponse, Json, Response};
use serde_json::{Map, Value, json};

use super::access::{Halt, Refusal, authorize, settle};
use super::{Params, ROUTE};
use crate::form::choice::text;
use crate::mcp::{Grant, Maker, Outcome, invoke};
use crate::panel::{Entry, Panel};

pub(crate) const SHOW_RECORDS: &str = "show_records";

const SHOW_DESCRIPTION: &str = "Shows the user a table of a resource's records inside the chat. The interface renders the table, so do not repeat the rows in your reply. Use it when the user wants to see a list; use list_records when you need the data yourself. Takes the same search, filters and sort as list_records.";

pub(crate) fn definition(list_records: &Value) -> super::ToolDefinition {
    let mut properties = Map::new();
    for name in ["resource", "search", "filters", "sort"] {
        properties.insert(name.to_owned(), list_records["properties"][name].clone());
    }
    properties.insert(
        "title".to_owned(),
        json!({ "type": "string", "description": "A short heading for the table. Defaults to the resource's name." }),
    );
    super::ToolDefinition {
        name: SHOW_RECORDS.to_owned(),
        description: SHOW_DESCRIPTION.to_owned(),
        schema: json!({
            "type": "object",
            "properties": properties,
            "required": ["resource"],
            "additionalProperties": false,
        }),
    }
}

#[derive(Default)]
struct Listing {
    resource: String,
    search: Option<String>,
    sort: Option<String>,
    filters: Map<String, Value>,
    page: Option<String>,
    cursor: Option<String>,
}

impl Listing {
    fn from_arguments(arguments: &Map<String, Value>) -> Self {
        let given = |name: &str| arguments.get(name).map(text).filter(|value| !value.is_empty());
        Self {
            resource: given("resource").unwrap_or_default(),
            search: given("search"),
            sort: given("sort"),
            filters: arguments
                .get("filters")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default(),
            page: None,
            cursor: None,
        }
    }

    fn from_query(resource: String, query: &str) -> Self {
        let mut listing = Self {
            resource,
            ..Self::default()
        };
        for (name, value) in form_urlencoded::parse(query.as_bytes()) {
            let value = value.into_owned();
            if value.is_empty() {
                continue;
            }
            match name.as_ref() {
                "search" => listing.search = Some(value),
                "sort" => listing.sort = Some(value),
                "page" => listing.page = Some(value),
                "cursor" => listing.cursor = Some(value),
                other => {
                    if let Some(filter) = other.strip_prefix("filters[").and_then(|rest| rest.strip_suffix(']')) {
                        listing.filters.insert(filter.to_owned(), Value::String(value));
                    }
                }
            }
        }
        listing
    }

    fn arguments(&self) -> Map<String, Value> {
        let mut arguments = Map::new();
        arguments.insert("resource".into(), json!(self.resource));
        for (name, value) in [
            ("search", &self.search),
            ("sort", &self.sort),
            ("page", &self.page),
            ("cursor", &self.cursor),
        ] {
            if let Some(value) = value {
                arguments.insert(name.into(), json!(value));
            }
        }
        if !self.filters.is_empty() {
            arguments.insert("filters".into(), Value::Object(self.filters.clone()));
        }
        arguments
    }

    fn query(&self) -> String {
        let mut query = form_urlencoded::Serializer::new(String::new());
        for (name, value) in [("search", &self.search), ("sort", &self.sort)] {
            if let Some(value) = value {
                query.append_pair(name, value);
            }
        }
        for (name, value) in &self.filters {
            let rendered = match value {
                Value::String(value) => value.clone(),
                Value::Object(_) | Value::Array(_) => value.to_string(),
                other => text(other),
            };
            query.append_pair(&format!("filters[{name}]"), &rendered);
        }
        query.finish()
    }
}

fn plural_label(panel: &Panel, slug: &str) -> Option<String> {
    match panel.entry(slug)? {
        Entry::Resource(resource) => Some(resource.plural_label()),
        Entry::Page(_) => None,
    }
}

pub(crate) async fn show(
    panel: &Arc<Panel>,
    grant: &Grant,
    maker: Maker,
    input: Map<String, Value>,
) -> (Outcome, Option<Value>) {
    let listing = Listing::from_arguments(&input);
    let listed = invoke(panel, grant, maker, "list_records", listing.arguments()).await;
    if listed.is_error {
        return (listed, None);
    }
    let title = input
        .get("title")
        .map(text)
        .filter(|title| !title.is_empty())
        .or_else(|| plural_label(panel, &listing.resource))
        .unwrap_or_else(|| listing.resource.clone());
    let query = listing.query();
    let mut url = format!("{}/{ROUTE}/records/{}", panel.prefix(), listing.resource);
    if !query.is_empty() {
        url = format!("{url}?{query}");
    }
    let mut shown = json!({ "shown": true });
    if let Some(total) = listed.value["pagination"]["total"].as_u64() {
        shown["total"] = total.into();
    }
    let view = json!({ "kind": "records", "url": url, "title": title });
    (
        Outcome {
            value: shown,
            is_error: false,
        },
        Some(view),
    )
}

fn refusal(outcome: &Outcome) -> Refusal {
    let code = outcome.value["error"].as_str().unwrap_or("rejected");
    let message = outcome.value["message"]
        .as_str()
        .unwrap_or("The records could not be listed.");
    let status = match code {
        "forbidden" => 403,
        "unknown_resource" | "operation_not_available" | "not_found" => 404,
        "internal_error" => 500,
        _ => 422,
    };
    Refusal::new(status, "records_unavailable", message)
}

fn pagination(listed: &Value) -> Value {
    let source = &listed["pagination"];
    json!({
        "mode": source["mode"],
        "page": source["page"],
        "lastPage": source["lastPage"],
        "total": source["total"],
        "hasMore": source["hasMore"].as_bool().unwrap_or(!source["nextCursor"].is_null()),
        "nextCursor": source["nextCursor"],
        "previousCursor": source["previousCursor"],
    })
}

fn describe(panel: &Panel, slug: &str, listed: &Value) -> Value {
    let Some(Entry::Resource(resource)) = panel.entry(slug) else {
        return Value::Null;
    };
    let prefix = panel.prefix();
    let described = resource.mcp().schema(panel);
    let columns: Vec<Value> = described["list"]["columns"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|column| json!({ "name": column["name"], "label": column["label"], "sortable": column["sortable"] }))
        .collect();
    let rows: Vec<Value> = listed["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| {
            let values: Map<String, Value> = columns
                .iter()
                .filter_map(|column| column["name"].as_str())
                .map(|name| (name.to_owned(), row["values"][name].clone()))
                .collect();
            json!({
                "key": row["key"],
                "url": (row["canUpdate"] == true).then(|| format!("{prefix}/{slug}/{}/edit", text(&row["key"]))),
                "values": values,
            })
        })
        .collect();
    json!({
        "title": resource.plural_label(),
        "indexUrl": format!("{prefix}/{slug}"),
        "columns": columns,
        "rows": rows,
        "pagination": pagination(listed),
        "sort": listed["sort"],
        "searchable": described["list"]["searchable"],
        "search": listed["search"],
        "filters": applied_filters(&described["list"]["filters"], &listed["filters"]),
    })
}

fn applied_filters(available: &Value, applied: &Value) -> Vec<Value> {
    available
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|filter| {
            let value = applied.get(filter["name"].as_str()?).filter(|value| !value.is_null())?;
            let display = filter["options"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|option| text(&option["value"]) == text(value))
                .map_or_else(|| text(value), |option| text(&option["label"]));
            Some(json!({ "name": filter["name"], "label": filter["label"], "value": value, "display": display }))
        })
        .collect()
}

pub(crate) async fn records(panel: Arc<Panel>, params: Params, request: Request) -> laravel::Result<Response> {
    settle(async {
        let (parts, _) = request.into_parts();
        let query = parts.uri.query().unwrap_or_default().to_owned();
        let access = authorize(&panel, parts, params.tenant).await?;
        let slug = params
            .resource
            .ok_or_else(|| Halt::from(Refusal::new(404, "not_found", "Unknown resource.")))?;
        let listing = Listing::from_query(slug.clone(), &query);
        let listed = invoke(&panel, &access.grant, access.maker, "list_records", listing.arguments()).await;
        if listed.is_error {
            return Err(refusal(&listed).into());
        }
        Ok(Json(describe(&panel, &slug, &listed.value)).into_response())
    })
    .await
}
