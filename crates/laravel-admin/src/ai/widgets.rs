use std::sync::Arc;

use laravel::axum::extract::Request;
use laravel::axum::http::Method;
use laravel::http::{IntoResponse, Json, Response};
use serde_json::{Map, Value, json};

use super::access::{Halt, Refusal, authorize, settle};
use super::{Params, ROUTE, ToolDefinition};
use crate::form::choice::text;
use crate::mcp::{Maker, Outcome};
use crate::panel::Panel;
use crate::widget::Widget;

pub(crate) const SHOW_WIDGET: &str = "show_widget";

const SHOW_DESCRIPTION: &str = "Shows the user one of the dashboard's own widgets (a figure or a chart) inside the chat. The application computes the data and the interface renders it, so you never see the numbers and must not state them. Use it when the user asks for something the dashboard already shows. Call it without `widget` to list the widgets and the dashboard filters you can apply. Table widgets cannot be shown: use show_records for tables.";

pub(crate) fn definition() -> ToolDefinition {
    ToolDefinition {
        name: SHOW_WIDGET.to_owned(),
        description: SHOW_DESCRIPTION.to_owned(),
        schema: json!({
            "type": "object",
            "properties": {
                "widget": { "type": "string", "description": "The widget's name. Omit to list the widgets and filters." },
                "filters": { "type": "object", "description": "Dashboard filter values by filter name, such as {\"period\": \"last_30_days\"}. A date range takes a preset name or `from..to` (YYYY-MM-DD).", "additionalProperties": true },
                "title": { "type": "string", "description": "A short heading above the widget. Defaults to the widget's own heading." },
            },
            "additionalProperties": false,
        }),
    }
}

fn failure(code: &str, message: impl Into<String>) -> (Outcome, Option<Value>) {
    let value = json!({ "error": code, "message": message.into() });
    (Outcome { value, is_error: true }, None)
}

fn heading(widget: &Widget) -> Option<&str> {
    ["heading", "label"]
        .into_iter()
        .find_map(|name| widget.props.get(name)?.as_str())
}

fn query(filters: &Map<String, Value>) -> String {
    filters
        .iter()
        .map(|(name, value)| (name, text(value)))
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| {
            let name: String = form_urlencoded::byte_serialize(name.as_bytes()).collect();
            let value: String = form_urlencoded::byte_serialize(value.as_bytes()).collect();
            format!("filters[{name}]={value}")
        })
        .collect::<Vec<_>>()
        .join("&")
}

async fn request_of(maker: Maker, query: &str) -> laravel::Result<laravel::http::Request> {
    let tenant = maker.path_tenant().map(str::to_owned);
    Ok(maker
        .make(Method::GET, query, None, tenant.as_deref(), false)
        .await?
        .request)
}

pub(crate) async fn show(panel: &Arc<Panel>, maker: Maker, input: Map<String, Value>) -> (Outcome, Option<Value>) {
    let given = |name: &str| input.get(name).map(text).filter(|value| !value.is_empty());
    let filters = input
        .get("filters")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let known = panel.dashboard_filter_listing();
    let unknown: Vec<&str> = filters
        .keys()
        .map(String::as_str)
        .filter(|name| !known.iter().any(|filter| filter["name"] == *name))
        .collect();
    if !unknown.is_empty() {
        let valid: Vec<&str> = known.iter().filter_map(|filter| filter["name"].as_str()).collect();
        return failure(
            "unknown_filters",
            format!(
                "The dashboard has no filter named {}. Valid filters: {}.",
                unknown.join(", "),
                valid.join(", ")
            ),
        );
    }
    let query = query(&filters);
    let request = match request_of(maker, &query).await {
        Ok(request) => request,
        Err(error) => {
            laravel::report(error);
            return failure("internal_error", "Something went wrong on the server.");
        }
    };
    let Some(name) = given("widget") else {
        let widgets: Vec<Value> = panel
            .dashboard_widgets(&request)
            .await
            .iter()
            .filter(|(_, widget)| widget.kind != "table")
            .map(|(name, widget)| json!({ "name": name, "type": widget.kind, "heading": heading(widget) }))
            .collect();
        let outcome = Outcome {
            value: json!({ "widgets": widgets, "filters": known }),
            is_error: false,
        };
        return (outcome, None);
    };
    let widget = match panel.dashboard_widget(&request, &name).await {
        Ok(widget) => widget,
        Err(names) => {
            return failure(
                "unknown_widget",
                format!(
                    "There is no widget `{name}` on the dashboard. Available: {}.",
                    names.join(", ")
                ),
            );
        }
    };
    if widget.kind == "table" {
        return failure(
            "table_widget",
            format!("`{name}` is a table widget, which cannot be shown in the chat. Use show_records instead."),
        );
    }
    if widget.kind == "widget-error" {
        return failure("widget_failed", format!("The widget `{name}` could not be loaded."));
    }
    let title = given("title")
        .or_else(|| heading(&widget).map(str::to_owned))
        .unwrap_or_else(|| name.clone());
    let segment: String = form_urlencoded::byte_serialize(name.as_bytes()).collect();
    let mut url = format!("{}/{ROUTE}/widgets/{segment}", panel.prefix());
    if !query.is_empty() {
        url = format!("{url}?{query}");
    }
    let outcome = Outcome {
        value: json!({ "shown": true, "type": widget.kind, "heading": heading(&widget) }),
        is_error: false,
    };
    (outcome, Some(json!({ "kind": "widget", "url": url, "title": title })))
}

pub(crate) async fn widget(panel: Arc<Panel>, params: Params, request: Request) -> laravel::Result<Response> {
    settle(async {
        let (parts, _) = request.into_parts();
        let query = parts.uri.query().unwrap_or_default().to_owned();
        let access = authorize(&panel, parts, params.tenant).await?;
        let unavailable = || Halt::from(Refusal::new(404, "not_found", "Unknown widget."));
        let name = params.widget.ok_or_else(unavailable)?;
        let tenant = access.maker.path_tenant().map(str::to_owned);
        let made = access
            .maker
            .make(Method::GET, &query, None, tenant.as_deref(), false)
            .await?;
        match panel.dashboard_widget(&made.request, &name).await {
            Ok(widget) if widget.kind != "table" => Ok(Json(widget).into_response()),
            _ => Err(unavailable()),
        }
    })
    .await
}
