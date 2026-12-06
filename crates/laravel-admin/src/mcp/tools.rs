use std::sync::Arc;

use laravel::axum::http::Method;
use laravel::validation::InvalidInput;
use serde_json::{Map, Value, json};

use super::config::{Mcp, Operation};
use super::custom::{McpContext, McpTool, unknown_tool};
use super::grant::Grant;
use super::protocol::{self, RpcError};
use super::server::Maker;
use crate::access::activity;
use crate::form::choice::text;
use crate::panel::{Entry, Panel};
use crate::resource::{ErasedResource, VERSION_FIELD};

const INSTRUCTIONS: &str = "This server operates an admin panel. Work in this order: list_resources to see what exists, \
describe_resource before touching a resource you have not used (it gives the JSON Schemas of its fields, its filters, \
actions and relations), then list_records / get_record to read and create_record / update_record to write. You act as \
the token's user and are bound by the same permissions and validation as the admin UI: a result with isError true \
explains what was refused, and for validation failures lists the messages per field, so fix the data and call again. \
Deleting and other destructive operations exist only where the resource allows them. When the panel has tenants, pass \
`tenant` (the tenant's slug) to every call.";

const BUILTIN: [(&str, Option<Operation>); 11] = [
    ("list_resources", None),
    ("describe_resource", None),
    ("list_records", Some(Operation::List)),
    ("get_record", Some(Operation::Get)),
    ("create_record", Some(Operation::Create)),
    ("update_record", Some(Operation::Update)),
    ("delete_record", Some(Operation::Delete)),
    ("run_action", Some(Operation::RunAction)),
    ("run_bulk_action", Some(Operation::RunBulkAction)),
    ("attach_records", Some(Operation::Attach)),
    ("detach_records", Some(Operation::Detach)),
];

pub(crate) async fn dispatch(
    panel: &Arc<Panel>,
    grant: &Grant,
    maker: Maker,
    method: &str,
    params: Value,
) -> Result<Value, RpcError> {
    match method {
        "initialize" => Ok(initialize(panel, &params)),
        "ping" => Ok(json!({})),
        "server/discover" => Ok(json!({
            "supportedVersions": protocol::VERSIONS,
            "capabilities": { "tools": { "listChanged": false } },
            "instructions": INSTRUCTIONS,
            "_meta": { "io.modelcontextprotocol/serverInfo": server_info(panel) },
        })),
        "tools/list" => Ok(json!({ "tools": definitions(panel, grant) })),
        "tools/call" => call(panel, grant, maker, params).await,
        _ => Err(RpcError::new(
            protocol::METHOD_NOT_FOUND,
            format!("Method not found: {method}"),
        )),
    }
}

fn server_info(panel: &Panel) -> Value {
    json!({
        "name": "laravel-admin",
        "title": panel.title(),
        "version": env!("CARGO_PKG_VERSION"),
    })
}

fn initialize(panel: &Panel, params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    json!({
        "protocolVersion": protocol::negotiate(requested),
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": server_info(panel),
        "instructions": INSTRUCTIONS,
    })
}

struct Visible {
    resource: Arc<dyn ErasedResource>,
    config: Mcp,
    slug: String,
}

fn visible(panel: &Panel, grant: &Grant) -> Vec<Visible> {
    panel
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            Entry::Resource(resource) => Some(resource),
            Entry::Page(_) => None,
        })
        .filter_map(|resource| {
            let slug = resource.slug();
            let config = resource.mcp().config();
            (grant.allows_resource(&slug) && !config.is_disabled()).then(|| Visible {
                resource: Arc::clone(resource),
                config,
                slug,
            })
        })
        .collect()
}

fn offered<'a>(visible: &'a [Visible], grant: &Grant, operation: Operation) -> Vec<&'a Visible> {
    if operation.is_write() && !grant.can_write() {
        return Vec::new();
    }
    visible.iter().filter(|entry| entry.config.allows(operation)).collect()
}

struct Described {
    tool: Tool,
    annotations: Value,
}

fn described(panel: &Panel, grant: &Grant, tenant_argument: bool) -> Vec<Described> {
    let visible = visible(panel, grant);
    let tenanted = panel.tenancy().is_some() && tenant_argument;
    let mut tools: Vec<Described> = BUILTIN
        .iter()
        .filter_map(|(name, operation)| {
            let slugs: Vec<&str> = match operation {
                Some(operation) => {
                    let offered = offered(&visible, grant, *operation);
                    if offered.is_empty() {
                        return None;
                    }
                    offered.iter().map(|entry| entry.slug.as_str()).collect()
                }
                None => visible.iter().map(|entry| entry.slug.as_str()).collect(),
            };
            Some(builtin_definition(name, &slugs, tenanted))
        })
        .collect();
    tools.extend(
        panel
            .mcp
            .tools()
            .iter()
            .filter(|tool| tool.handler.is_some() && (!tool.writes || grant.can_write()))
            .map(|tool| {
                let mut schema = tool.schema.to_value();
                if tenanted && tool.tenant_scoped {
                    schema["properties"]["tenant"] = tenant_property();
                }
                Described {
                    tool: Tool {
                        name: tool.name.clone(),
                        description: tool.description.clone(),
                        schema,
                    },
                    annotations: json!({ "readOnlyHint": !tool.writes }),
                }
            }),
    );
    tools
}

fn definitions(panel: &Panel, grant: &Grant) -> Vec<Value> {
    described(panel, grant, true)
        .into_iter()
        .map(|described| {
            json!({
                "name": described.tool.name,
                "description": described.tool.description,
                "inputSchema": described.tool.schema,
                "annotations": described.annotations,
            })
        })
        .collect()
}

pub(crate) struct Tool {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

pub(crate) fn offered_tools(panel: &Panel, grant: &Grant, tenant_argument: bool) -> Vec<Tool> {
    described(panel, grant, tenant_argument)
        .into_iter()
        .map(|described| described.tool)
        .collect()
}

fn tenant_property() -> Value {
    json!({
        "type": "string",
        "description": "The slug of the tenant (team, workspace...) to work in. Required unless the MCP URL already contains it as `{panel}/{tenant}/mcp`."
    })
}

fn object(properties: &[(&str, Value)], required: &[&str], tenanted: bool) -> Value {
    let mut properties: Map<String, Value> = properties
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    if tenanted {
        properties.insert("tenant".into(), tenant_property());
    }
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn builtin_definition(name: &str, slugs: &[&str], tenanted: bool) -> Described {
    let resource =
        json!({ "type": "string", "enum": slugs, "description": "The resource's slug, from list_resources." });
    let key = json!({ "type": ["string", "integer"], "description": "The record's key, as listed in `key` by list_records." });
    let data = |what: &str| json!({ "type": "object", "description": format!("{what} Keys are field names; see describe_resource.") });
    let (description, schema, read_only, destructive) = match name {
        "list_resources" => (
            "Lists the resources (record types such as posts or customers) this admin panel lets you work with, with what you may do with each. Start here. Only resources your token and signed-in user may see are listed. Call describe_resource before using a resource you have not used yet.".to_owned(),
            object(&[], &[], tenanted),
            true,
            false,
        ),
        "describe_resource" => (
            "Describes one resource: its fields as JSON Schemas for create_record and update_record (required fields, types, allowed values, lengths, formats, and the conditions that hide, disable or require a field: a hidden or disabled field is ignored on write), its table columns, filters, sortable columns and pagination mode, its row, bulk and header actions with the input each takes, and its relations that records can be attached to. Call this before creating or updating records of a resource, and before running one of its actions.".to_owned(),
            object(&[("resource", resource)], &["resource"], tenanted),
            true,
            false,
        ),
        "list_records" => (
            "Lists a resource's records exactly as the admin table does: same search, filters, sorting, scopes and permissions. Returns `rows` (each with its `key`, the table's column `values` where relationship columns show labels, `canUpdate`, `canDelete` and the `actions` available for that row) and `pagination`. Filter names and values come from describe_resource (a select filter takes the option's value). Page with `page` (numbered pagination: `pagination.lastPage`, `hasMore`) or with `cursor` (cursor pagination: pass the previous response's `pagination.nextCursor`). Unknown filters are reported in `ignoredFilters`. Use get_record for a record's editable field values.".to_owned(),
            object(&[
                ("resource", resource),
                ("search", json!({ "type": "string", "description": "Free-text search, as the table's search box." })),
                ("filters", json!({ "type": "object", "description": "Filter values by filter name, such as {\"status\": \"draft\"}. Values are strings or numbers; a date range is a preset name or `from..to` (YYYY-MM-DD).", "additionalProperties": true })),
                ("sort", json!({ "type": "string", "description": "A sortable column name, with a leading `-` for descending, such as `-created_at`." })),
                ("page", json!({ "type": "integer", "minimum": 1, "description": "Page number, for resources with numbered pagination." })),
                ("cursor", json!({ "type": "string", "description": "Opaque cursor from the previous response's pagination.nextCursor or previousCursor, for resources with cursor pagination." })),
            ], &["resource"], tenanted),
            true,
            false,
        ),
        "get_record" => (
            "Reads one record: its `values` (the form's field values, the table's columns, and the keys of many-to-many relations), its title, its `version` (pass it to update_record to detect changes made since), and whether you may update (`canUpdate`) or delete (`canDelete`) it.".to_owned(),
            object(&[("resource", resource), ("key", key)], &["resource", "key"], tenanted),
            true,
            false,
        ),
        "create_record" => (
            "Creates a record through the same validation, authorization and defaults as the admin form. `data` holds the field values by field name, as described by describe_resource (createSchema); fields hidden or disabled by their conditions are ignored. When validation fails the result has isError true and `fields` maps each field name to its messages: correct the values and call again. Returns the created record. Tenant ownership is set for you.".to_owned(),
            object(&[("resource", resource), ("data", data("The new record's field values."))], &["resource", "data"], tenanted),
            false,
            false,
        ),
        "update_record" => (
            "Updates a record through the same validation and authorization as the admin form. Send only the fields you want to change in `data`; every other field keeps its current value. Pass `version` (the `version` get_record returned) to refuse the update, with the `conflict` failure, when the record changed since you read it. Fields hidden or disabled by their conditions cannot be written and are ignored. Failures come back as isError with `fields` mapping field names to messages. Returns the updated record.".to_owned(),
            object(&[("resource", resource), ("key", key), ("data", data("The fields to change.")), ("version", json!({ "type": "string", "description": "The `version` get_record returned; when given, the update is refused if the record changed since." }))], &["resource", "key", "data"], tenanted),
            false,
            false,
        ),
        "delete_record" => (
            "Permanently deletes a record, subject to the resource's delete permission. This cannot be undone: confirm with the user first unless they asked for it. Available only for resources that allow destructive operations.".to_owned(),
            object(&[("resource", resource), ("key", key)], &["resource", "key"], tenanted),
            false,
            true,
        ),
        "run_action" => (
            "Runs a custom action of a resource: a row action on one record (pass `key`) or a header action that targets no record (omit `key`). Actions, their `scope`, whether they are destructive and the `input` they take in `data` are listed by describe_resource under `actions`. An action that is not visible or authorized for the record is refused. Returns the messages the action reported. Built-in edit and delete are not actions: use update_record and delete_record. On resources with soft deletes, delete_record moves a record to the trash, `restore` brings it back, and `force_delete` removes it for good (destructive); list trashed records with the `trashed` filter (`with` or `only`).".to_owned(),
            object(&[
                ("resource", resource),
                ("action", json!({ "type": "string", "description": "The action's name from describe_resource." })),
                ("key", json!({ "type": ["string", "integer"], "description": "The record to run a row action on. Omit for a header action." })),
                ("data", data("The action's form input, when it has one.")),
            ], &["resource", "action"], tenanted),
            false,
            false,
        ),
        "run_bulk_action" => (
            "Runs a bulk action on several records at once. Select them with `keys` (at most 500) or with `matching`, the table's `search` and `filters`, to run on every matching row. Records the action is not visible or authorized for are skipped, and the result message says how many ran. The action's name and `input` schema are in describe_resource under `actions` with scope `bulk`.".to_owned(),
            object(&[
                ("resource", resource),
                ("action", json!({ "type": "string", "description": "The bulk action's name from describe_resource." })),
                ("keys", json!({ "type": "array", "items": { "type": ["string", "integer"] }, "maxItems": 500, "description": "Keys of the records to run on." })),
                ("matching", json!({ "type": "object", "description": "Instead of keys: every row matching `search` and `filters`, as list_records would list.", "properties": { "search": { "type": "string" }, "filters": { "type": "object" } } })),
                ("data", data("The action's form input, when it has one.")),
            ], &["resource", "action"], tenanted),
            false,
            false,
        ),
        "attach_records" => (
            "Links records to a record through a many-to-many relation, such as adding tags to a post. `relation` is a relation with `attachable: true` in describe_resource; `ids` are the keys of the records to link, which must not be linked yet. Needs permission to update the record.".to_owned(),
            object(&[
                ("resource", resource),
                ("key", key),
                ("relation", json!({ "type": "string", "description": "The relation's name from describe_resource." })),
                ("ids", json!({ "type": "array", "items": { "type": ["string", "integer"] }, "minItems": 1, "description": "Keys of the records to link." })),
            ], &["resource", "key", "relation", "ids"], tenanted),
            false,
            false,
        ),
        _ => (
            "Unlinks records from a record's many-to-many relation, such as removing tags from a post. Only the link is removed; the records themselves stay. `ids` must be linked to the record now. Available only for resources that allow destructive operations.".to_owned(),
            object(&[
                ("resource", resource),
                ("key", key),
                ("relation", json!({ "type": "string", "description": "The relation's name from describe_resource." })),
                ("ids", json!({ "type": "array", "items": { "type": ["string", "integer"] }, "minItems": 1, "description": "Keys of the records to unlink." })),
            ], &["resource", "key", "relation", "ids"], tenanted),
            false,
            true,
        ),
    };
    Described {
        tool: Tool {
            name: name.to_owned(),
            description,
            schema,
        },
        annotations: json!({ "readOnlyHint": read_only, "destructiveHint": destructive, "idempotentHint": read_only, "openWorldHint": false }),
    }
}

pub(crate) struct Failure {
    code: &'static str,
    message: String,
    fields: Option<Value>,
}

impl Failure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            fields: None,
        }
    }

    fn structured(&self) -> Value {
        let mut structured = json!({ "error": self.code, "message": self.message });
        if let Some(fields) = &self.fields {
            structured["fields"] = fields.clone();
        }
        structured
    }

    fn into_result(self) -> Value {
        let structured = self.structured();
        let rendered = match structured.get("fields") {
            Some(fields) => format!("{} ({}) {}", self.message, self.code, fields),
            None => format!("{} ({})", self.message, self.code),
        };
        json!({ "content": [{ "type": "text", "text": rendered }], "structuredContent": structured, "isError": true })
    }
}

fn read_only(grant: &Grant) -> Failure {
    match grant {
        Grant::Token(_) => Failure::new("read_only_token", "This token can only read."),
        Grant::Assistant(_) => Failure::new("read_only", "The assistant can only read in this panel."),
    }
}

fn failure_of(error: laravel::Error) -> Failure {
    if let Some(invalid) = error.downcast_ref::<InvalidInput>() {
        if invalid.errors().contains_key(VERSION_FIELD) {
            return Failure::new(
                "conflict",
                "The record changed since you read it. Call get_record again and re-apply your change to the current values.",
            );
        }
        let mut failure = Failure::new(
            "validation_failed",
            "The data was rejected. Fix the listed fields and try again.",
        );
        failure.fields = serde_json::to_value(invalid.errors()).ok();
        return failure;
    }
    match error.status().as_u16() {
        401 => Failure::new("unauthenticated", "The token's user can no longer be found."),
        403 => Failure::new("forbidden", "You are not allowed to do that."),
        404 => Failure::new(
            "not_found",
            "Not found: the record, action, relation or tenant does not exist, or is not available to you.",
        ),
        409 | 410 => Failure::new("conflict", "The request conflicts with the current state."),
        status if (400..500).contains(&status) => {
            Failure::new("rejected", format!("The request was rejected (HTTP {status})."))
        }
        _ => {
            laravel::report(error);
            Failure::new("internal_error", "Something went wrong on the server.")
        }
    }
}

fn completed(value: Value) -> Value {
    let rendered = serde_json::to_string(&value).unwrap_or_default();
    json!({ "content": [{ "type": "text", "text": rendered }], "structuredContent": value, "isError": false })
}

async fn call(panel: &Arc<Panel>, grant: &Grant, maker: Maker, params: Value) -> Result<Value, RpcError> {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return Err(RpcError::invalid_params("`name` is required."));
    };
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(arguments)) => arguments.clone(),
        Some(_) => return Err(RpcError::invalid_params("`arguments` must be an object.")),
    };
    match run(panel, grant, maker, name, arguments).await {
        None => Err(unknown_tool(name)),
        Some(Ok(value)) => Ok(completed(value)),
        Some(Err(failure)) => Ok(failure.into_result()),
    }
}

pub(crate) struct Outcome {
    pub value: Value,
    pub is_error: bool,
}

pub(crate) async fn invoke(
    panel: &Arc<Panel>,
    grant: &Grant,
    maker: Maker,
    name: &str,
    arguments: Map<String, Value>,
) -> Outcome {
    match run(panel, grant, maker, name, arguments).await {
        Some(Ok(value)) => Outcome { value, is_error: false },
        Some(Err(failure)) => Outcome {
            value: failure.structured(),
            is_error: true,
        },
        None => Outcome {
            value: json!({ "error": "unknown_tool", "message": format!("Unknown tool: {name}") }),
            is_error: true,
        },
    }
}

async fn run(
    panel: &Arc<Panel>,
    grant: &Grant,
    maker: Maker,
    name: &str,
    arguments: Map<String, Value>,
) -> Option<Result<Value, Failure>> {
    let visible = visible(panel, grant);
    if let Some((_, operation)) = BUILTIN.iter().find(|(builtin, _)| *builtin == name) {
        if let Some(operation) = operation
            && offered(&visible, grant, *operation).is_empty()
        {
            return None;
        }
        return Some(builtin(panel, grant, maker, &visible, name, arguments).await);
    }
    let tool = panel
        .mcp
        .tools()
        .iter()
        .find(|tool| tool.name == name && tool.handler.is_some())?;
    if tool.writes && !grant.can_write() {
        return None;
    }
    let outcome = custom(panel, grant, maker, tool, arguments).await;
    Some(outcome.map(|value| match value {
        Value::Object(_) => value,
        other => json!({ "result": other }),
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Effect {
    Read,
    Write,
    Destructive,
}

pub(crate) fn effect(panel: &Panel, grant: &Grant, name: &str, arguments: &Map<String, Value>) -> Effect {
    if let Some((_, operation)) = BUILTIN.iter().find(|(builtin, _)| *builtin == name) {
        return match name {
            "delete_record" | "detach_records" => Effect::Destructive,
            "run_action" | "run_bulk_action" => action_effect(panel, grant, name, arguments),
            _ if operation.is_some_and(Operation::is_write) => Effect::Write,
            _ => Effect::Read,
        };
    }
    match panel.mcp.tools().iter().find(|tool| tool.name == name) {
        Some(tool) if !tool.writes => Effect::Read,
        _ => Effect::Write,
    }
}

fn action_effect(panel: &Panel, grant: &Grant, name: &str, arguments: &Map<String, Value>) -> Effect {
    let Some(entry) = resource_of(panel, grant, arguments) else {
        return Effect::Write;
    };
    let scope = if name == "run_bulk_action" {
        "bulk"
    } else if arguments.get("key").is_some_and(|key| !key.is_null()) {
        "row"
    } else {
        "header"
    };
    let described = entry.resource.mcp().schema(panel);
    let destructive = arguments.get("action").and_then(Value::as_str).is_some_and(|action| {
        described["actions"].as_array().into_iter().flatten().any(|candidate| {
            candidate["name"] == action && candidate["scope"] == scope && candidate["destructive"] == true
        })
    });
    if destructive {
        Effect::Destructive
    } else {
        Effect::Write
    }
}

pub(crate) fn subject(panel: &Panel, grant: &Grant, name: &str, arguments: &Map<String, Value>) -> Option<String> {
    if name == "list_resources" || !BUILTIN.iter().any(|(builtin, _)| *builtin == name) {
        return None;
    }
    let entry = resource_of(panel, grant, arguments)?;
    Some(match name {
        "describe_resource" | "list_records" => entry.resource.plural_label(),
        _ => entry.resource.label(),
    })
}

fn resource_of(panel: &Panel, grant: &Grant, arguments: &Map<String, Value>) -> Option<Visible> {
    let slug = arguments.get("resource").and_then(Value::as_str)?;
    visible(panel, grant).into_iter().find(|entry| entry.slug == slug)
}

async fn custom(
    panel: &Arc<Panel>,
    grant: &Grant,
    maker: Maker,
    tool: &McpTool,
    arguments: Map<String, Value>,
) -> Result<Value, Failure> {
    let tenant = if tool.tenant_scoped {
        tenant_of(panel, &arguments, &maker)?
    } else {
        None
    };
    let mut body = arguments;
    body.remove("tenant");
    tool.schema.check(&body).map_err(|invalid| failure_of(invalid.into()))?;
    let made = maker
        .make(Method::POST, "", Some(&Value::Object(body)), tenant.as_deref(), false)
        .await
        .map_err(failure_of)?;
    let handler = tool
        .handler
        .clone()
        .ok_or_else(|| Failure::new("internal_error", "The tool has no handler."))?;
    handler(McpContext {
        request: Arc::new(made.request),
        grant: grant.clone(),
        panel: Arc::clone(panel),
    })
    .await
    .map_err(failure_of)
}

fn tenant_of(panel: &Panel, arguments: &Map<String, Value>, maker: &Maker) -> Result<Option<String>, Failure> {
    if panel.tenancy().is_none() {
        return Ok(None);
    }
    let given = arguments.get("tenant").map(text).filter(|tenant| !tenant.is_empty());
    given
        .or_else(|| maker.path_tenant().map(str::to_owned))
        .map(Some)
        .ok_or_else(|| {
            Failure::new(
                "tenant_required",
                "This panel has tenants: pass `tenant` with the tenant's slug.",
            )
        })
}

fn string<'a>(arguments: &'a Map<String, Value>, name: &str) -> Result<&'a str, Failure> {
    arguments
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            Failure::new(
                "invalid_arguments",
                format!("`{name}` is required and must be a string."),
            )
        })
}

fn key(arguments: &Map<String, Value>, name: &str) -> Result<String, Failure> {
    match arguments.get(name) {
        Some(value @ (Value::String(_) | Value::Number(_))) if !text(value).is_empty() => Ok(text(value)),
        _ => Err(Failure::new(
            "invalid_arguments",
            format!("`{name}` is required: the record's key."),
        )),
    }
}

fn data(arguments: &Map<String, Value>, required: bool) -> Result<Map<String, Value>, Failure> {
    match arguments.get("data") {
        Some(Value::Object(data)) => Ok(data.clone()),
        None | Some(Value::Null) if !required => Ok(Map::new()),
        _ => Err(Failure::new(
            "invalid_arguments",
            "`data` is required and must be an object of field values.",
        )),
    }
}

fn keys(arguments: &Map<String, Value>, name: &str) -> Result<Vec<Value>, Failure> {
    match arguments.get(name) {
        Some(Value::Array(items))
            if items
                .iter()
                .all(|item| matches!(item, Value::String(_) | Value::Number(_))) =>
        {
            Ok(items.clone())
        }
        _ => Err(Failure::new(
            "invalid_arguments",
            format!("`{name}` must be a list of record keys."),
        )),
    }
}

fn pick<'a>(
    visible: &'a [Visible],
    grant: &Grant,
    arguments: &Map<String, Value>,
    operation: Option<Operation>,
) -> Result<&'a Visible, Failure> {
    let slug = string(arguments, "resource")?;
    let Some(found) = visible.iter().find(|entry| entry.slug == slug) else {
        let known: Vec<&str> = visible.iter().map(|entry| entry.slug.as_str()).collect();
        return Err(Failure::new(
            "unknown_resource",
            format!(
                "There is no resource `{slug}` available to you. Available: {}.",
                known.join(", ")
            ),
        ));
    };
    if let Some(operation) = operation {
        if operation.is_write() && !grant.can_write() {
            return Err(read_only(grant));
        }
        if !found.config.allows(operation) {
            let allowed: Vec<&str> = found.config.operations().into_iter().map(Operation::name).collect();
            return Err(Failure::new(
                "operation_not_available",
                format!(
                    "`{}` is not enabled for `{slug}` over MCP. Enabled: {}.",
                    operation.name(),
                    allowed.join(", ")
                ),
            ));
        }
    }
    Ok(found)
}

async fn builtin(
    panel: &Arc<Panel>,
    grant: &Grant,
    maker: Maker,
    visible: &[Visible],
    name: &str,
    arguments: Map<String, Value>,
) -> Result<Value, Failure> {
    let tenant = tenant_of(panel, &arguments, &maker)?;
    let tenant = tenant.as_deref();
    match name {
        "list_resources" => {
            let made = maker
                .make(Method::GET, "", None, tenant, false)
                .await
                .map_err(failure_of)?;
            let mut listed = Vec::new();
            for entry in visible {
                if !entry.resource.can_view_any(&made.request).await.map_err(failure_of)? {
                    continue;
                }
                let operations: Vec<&str> = entry
                    .config
                    .operations()
                    .into_iter()
                    .filter(|operation| grant.can_write() || !operation.is_write())
                    .map(Operation::name)
                    .collect();
                listed.push(json!({
                    "resource": entry.slug,
                    "label": entry.resource.plural_label(),
                    "description": entry.config.about(),
                    "operations": operations,
                }));
            }
            Ok(json!({ "resources": listed, "writable": grant.can_write() }))
        }
        "describe_resource" => {
            let entry = pick(visible, grant, &arguments, None)?;
            let made = maker
                .make(Method::GET, "", None, tenant, false)
                .await
                .map_err(failure_of)?;
            let mut described = entry
                .resource
                .mcp()
                .describe(panel, &made.request)
                .await
                .map_err(failure_of)?;
            if !grant.can_write() {
                described["operations"] = json!(
                    entry
                        .config
                        .operations()
                        .into_iter()
                        .filter(|operation| !operation.is_write())
                        .map(Operation::name)
                        .collect::<Vec<_>>()
                );
                if let Some(actions) = described["actions"].as_array_mut() {
                    for action in actions {
                        action["available"] = false.into();
                    }
                }
            }
            Ok(described)
        }
        "list_records" => {
            let entry = pick(visible, grant, &arguments, Some(Operation::List))?;
            let query = list_query(&arguments);
            let made = maker
                .make(Method::GET, &query, None, tenant, false)
                .await
                .map_err(failure_of)?;
            let mut listed = entry
                .resource
                .mcp()
                .list(panel, made.request)
                .await
                .map_err(failure_of)?;
            let applied = listed["filters"].as_object().cloned().unwrap_or_default();
            let ignored: Vec<String> = arguments
                .get("filters")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter(|(name, _)| !applied.contains_key(*name))
                .map(|(name, _)| name.clone())
                .collect();
            if !ignored.is_empty() {
                listed["ignoredFilters"] = json!(ignored);
            }
            Ok(listed)
        }
        "get_record" => {
            let entry = pick(visible, grant, &arguments, Some(Operation::Get))?;
            let key = key(&arguments, "key")?;
            let made = maker
                .make(Method::GET, "", None, tenant, false)
                .await
                .map_err(failure_of)?;
            entry
                .resource
                .mcp()
                .get(panel, made.request, &key)
                .await
                .map_err(failure_of)
        }
        "create_record" => {
            let entry = pick(visible, grant, &arguments, Some(Operation::Create))?;
            let data = Value::Object(data(&arguments, true)?);
            let made = maker
                .make(Method::POST, "", Some(&data), tenant, true)
                .await
                .map_err(failure_of)?;
            let written = entry
                .resource
                .mcp()
                .create(panel, made.request)
                .await
                .map_err(failure_of)?;
            audit(
                grant,
                &entry.slug,
                "create",
                written.key.clone(),
                written.payload,
                made.actor,
            )
            .await;
            Ok(json!({ "created": true, "record": written.record }))
        }
        "update_record" => {
            let entry = pick(visible, grant, &arguments, Some(Operation::Update))?;
            let key = key(&arguments, "key")?;
            let mut data = data(&arguments, true)?;
            data.remove(VERSION_FIELD);
            if let Some(version) = arguments.get("version").and_then(Value::as_str) {
                data.insert(VERSION_FIELD.to_owned(), version.into());
            }
            let data = Value::Object(data);
            let made = maker
                .make(Method::PUT, "", Some(&data), tenant, true)
                .await
                .map_err(failure_of)?;
            let written = entry
                .resource
                .mcp()
                .update(panel, made.request, &key)
                .await
                .map_err(failure_of)?;
            audit(
                grant,
                &entry.slug,
                "update",
                written.key.clone(),
                written.payload,
                made.actor,
            )
            .await;
            Ok(json!({ "updated": true, "record": written.record }))
        }
        "delete_record" => {
            let entry = pick(visible, grant, &arguments, Some(Operation::Delete))?;
            let key = key(&arguments, "key")?;
            let made = maker
                .make(Method::DELETE, "", None, tenant, true)
                .await
                .map_err(failure_of)?;
            let written = entry
                .resource
                .mcp()
                .delete(panel, made.request, &key)
                .await
                .map_err(failure_of)?;
            audit(
                grant,
                &entry.slug,
                "delete",
                written.key.clone(),
                written.payload,
                made.actor,
            )
            .await;
            Ok(json!({ "deleted": true, "key": written.key }))
        }
        "run_action" | "run_bulk_action" => {
            let bulk = name == "run_bulk_action";
            let operation = if bulk {
                Operation::RunBulkAction
            } else {
                Operation::RunAction
            };
            let entry = pick(visible, grant, &arguments, Some(operation))?;
            let action = string(&arguments, "action")?;
            let mut body = Map::new();
            body.insert("data".into(), Value::Object(data(&arguments, false)?));
            let scope = if bulk {
                match (arguments.get("keys"), arguments.get("matching")) {
                    (Some(_), Some(_)) => {
                        return Err(Failure::new(
                            "invalid_arguments",
                            "Pass either `keys` or `matching`, not both.",
                        ));
                    }
                    (Some(_), None) => body.insert("keys".into(), Value::Array(keys(&arguments, "keys")?)),
                    (None, Some(Value::Object(matching))) => {
                        body.insert("matching".into(), Value::Object(matching.clone()))
                    }
                    _ => {
                        return Err(Failure::new(
                            "invalid_arguments",
                            "Pass `keys` or `matching` to say which records to run on.",
                        ));
                    }
                };
                "bulk"
            } else if arguments.get("key").is_some_and(|key| !key.is_null()) {
                body.insert(
                    "keys".into(),
                    Value::Array(vec![Value::String(key(&arguments, "key")?)]),
                );
                "row"
            } else {
                "header"
            };
            let described = entry.resource.mcp().schema(panel);
            let found = described["actions"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|candidate| candidate["name"] == action && candidate["scope"] == scope);
            let Some(found) = found else {
                if matches!(action, "export" | "export_bulk" | "import") {
                    return Err(Failure::new(
                        "operation_not_available",
                        format!("`{action}` produces or consumes files and is not available over MCP."),
                    ));
                }
                let names: Vec<&str> = described["actions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|candidate| candidate["scope"] == scope)
                    .filter_map(|candidate| candidate["name"].as_str())
                    .collect();
                return Err(Failure::new(
                    "unknown_action",
                    format!(
                        "`{}` has no {scope} action `{action}` available over MCP. Available: {}.",
                        entry.slug,
                        names.join(", ")
                    ),
                ));
            };
            if found["destructive"] == true && !entry.config.allows_destructive_actions() {
                return Err(Failure::new(
                    "operation_not_available",
                    format!(
                        "`{action}` is a destructive action, which `{}` does not allow over MCP.",
                        entry.slug
                    ),
                ));
            }
            let body = Value::Object(body);
            let made = maker
                .make(Method::POST, "", Some(&body), tenant, true)
                .await
                .map_err(failure_of)?;
            let messages = entry
                .resource
                .mcp()
                .run_action(panel, made.request, action)
                .await
                .map_err(failure_of)?;
            let (operation_name, record_key, payload) =
                activity::action_entry(action, body.as_object().cloned().unwrap_or_default());
            audit(grant, &entry.slug, &operation_name, record_key, payload, made.actor).await;
            Ok(json!({ "ran": action, "messages": messages }))
        }
        _ => {
            let attach = name == "attach_records";
            let operation = if attach { Operation::Attach } else { Operation::Detach };
            let entry = pick(visible, grant, &arguments, Some(operation))?;
            let key = key(&arguments, "key")?;
            let relation = string(&arguments, "relation")?;
            let ids = keys(&arguments, "ids")?;
            if ids.is_empty() {
                return Err(Failure::new(
                    "invalid_arguments",
                    "`ids` must name at least one record.",
                ));
            }
            let described = entry.resource.mcp().schema(panel);
            let attachable = described["relations"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|candidate| candidate["name"] == relation && candidate["attachable"] == true);
            if !attachable {
                return Err(Failure::new(
                    "unknown_relation",
                    format!(
                        "`{}` has no attachable relation `{relation}`; see `relations` in describe_resource.",
                        entry.slug
                    ),
                ));
            }
            let (action, body) = if attach {
                ("attach", json!({ "data": { "ids": ids } }))
            } else if ids.len() == 1 {
                ("detach", json!({ "keys": ids }))
            } else {
                ("detach_selected", json!({ "keys": ids }))
            };
            let made = maker
                .make(Method::POST, "", Some(&body), tenant, true)
                .await
                .map_err(failure_of)?;
            let messages = entry
                .resource
                .mcp()
                .relate(panel, made.request, &key, relation, action)
                .await
                .map_err(failure_of)?;
            let operation_name = if attach { "attach" } else { "detach" };
            audit(
                grant,
                &entry.slug,
                operation_name,
                Some(key),
                json!({ "relation": relation, "ids": ids }),
                made.actor,
            )
            .await;
            Ok(json!({ "relation": relation, "messages": messages }))
        }
    }
}

fn list_query(arguments: &Map<String, Value>) -> String {
    let mut query = form_urlencoded::Serializer::new(String::new());
    for name in ["search", "sort", "cursor"] {
        if let Some(value) = arguments.get(name).map(text).filter(|value| !value.is_empty()) {
            query.append_pair(name, &value);
        }
    }
    if let Some(page) = arguments.get("page").map(text).filter(|page| !page.is_empty()) {
        query.append_pair("page", &page);
    }
    for (name, value) in arguments
        .get("filters")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let rendered = match value {
            Value::String(value) => value.clone(),
            Value::Object(_) | Value::Array(_) => value.to_string(),
            other => text(other),
        };
        query.append_pair(&format!("filters[{name}]"), &rendered);
    }
    query.finish()
}

async fn audit(
    grant: &Grant,
    resource: &str,
    operation: &str,
    key: Option<String>,
    payload: Value,
    actor: Option<String>,
) {
    let mut entry = grant.activity(resource, operation).payload(payload);
    if let Some(key) = key {
        entry = entry.key(key);
    }
    if let Some(actor) = actor {
        entry = entry.actor_name(actor);
    }
    if let Err(error) = entry.record().await {
        laravel::report(error);
    }
}
