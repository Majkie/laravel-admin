# MCP server

A panel can expose its resources to AI assistants through the Model Context Protocol. The assistant acts as an access token's user, through the same validation, policies and tenant scoping as the UI.

```rust
panel
    .login::<User>()
    .access_tokens()
    .activity_log()
    .mcp()
    .resource::<PostResource>()
```

`mcp()` enables the endpoint. It needs to know which model owns access tokens: `login::<U>()` provides it, otherwise call `mcp_user::<U>()` (which also enables MCP). Run `laravel migrate`; MCP uses `admin_access_tokens` and `admin_activity`.

The endpoint is `POST {path}/mcp` (for `/admin`: `/admin/mcp`), JSON-RPC over plain HTTP. `GET` answers 405: there is no event stream. Supported protocol versions are `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`.

## Connecting Claude Code

1. Sign in to the panel, open **Access tokens**, create a token (name it, optionally make it read-only or limit it to some resources) and copy the secret; it is shown once.
2. Add the server:

```bash
claude mcp add --transport http laravel-admin https://your-app.test/admin/mcp --header "Authorization: Bearer lpa_your_token_here"
```

Any MCP client that speaks streamable HTTP works the same way: the URL is the panel's `/mcp`, and the token goes in the `Authorization: Bearer` header. A missing, invalid, revoked or expired token gets a `401` with a JSON-RPC error. With path tenancy use `https://your-app.test/admin/{tenant}/mcp` to pin the tenant (see [Tenancy](#tenancy)).

For local use without TLS, point at `http://localhost:8000/admin/mcp`.

## Tools

The tools a client sees depend on its token and the resources' MCP configuration. Tools whose operation nothing offers are not listed, and a read-only token sees no write tools.

| Tool | Operation | Does |
| --- | --- | --- |
| `list_resources` | always | Lists the resources the token and user may see, with their allowed operations. Start here. |
| `describe_resource` | always | A resource's fields as JSON Schemas for create and update (types, required, allowed values, lengths, formats and the conditions that hide, disable or require a field), its columns, filters, sortable columns, pagination mode, actions with their input, and relations. |
| `list_records` | `list` | The table as the UI shows it: search, filters, sort, scopes, permissions. Pages with `page` or, for cursor tables, `cursor`. Each row has its `key`, `values`, `canUpdate`, `canDelete`, the available `actions`. |
| `get_record` | `get` | One record's values, title, `version`, `canUpdate`, `canDelete`. |
| `create_record` | `create` | Creates through the form's validation. Validation failures come back as `isError` with `fields` mapping field names to messages. Tenant ownership is set for you. |
| `update_record` | `update` | Updates the fields you send; others keep their values. Pass the `version` `get_record` returned and the update fails with `conflict` if the record changed since (call `get_record` again and re-apply). Created and updated records carry their new `version`. |
| `delete_record` | `delete` | Deletes (soft-deletes when the model has `deleted_at`). Destructive. |
| `run_action` | `run_action` | A row action (pass `key`) or header action. |
| `run_bulk_action` | `run_bulk_action` | A bulk action on `keys` (at most 500) or on rows `matching` a search and filters. |
| `attach_records` | `attach` | Link records through a many-to-many relation. |
| `detach_records` | `detach` | Unlink them. Destructive. |

Hidden and disabled fields are ignored on write, exactly as in the form. Errors are structured: `validation_failed`, `forbidden`, `not_found`, `conflict`, `rejected`, `unauthenticated`, `internal_error`.

## Per-resource control

Override `Resource::mcp`:

```rust
fn mcp(mcp: Mcp) -> Mcp {
    mcp.only([Operation::List, Operation::Get, Operation::Update])
        .description("Blog posts. Titles must be unique.")
}
```

| Method | Effect |
| --- | --- |
| `disabled()` | The resource is invisible to MCP. |
| `only([Operation::..])` | Exactly these operations. |
| `read_only()` | `only([List, Get])`. |
| `allow_destructive()` | Also allow `Delete` and `Detach`, and destructive actions. |
| `description(text)` | Shown in `list_resources` and `describe_resource`, to tell the model what the resource is for. |

`Operation` is `List`, `Get`, `Create`, `Update`, `Delete`, `RunAction`, `RunBulkAction`, `Attach`, `Detach`. The default is everything except the destructive ones. Per token, `read_only()` and `resources([..])` narrow it further at issue time.

## Destructive operations

Delete and detach are off unless a resource calls `allow_destructive()`. An action is destructive over MCP only when it is flagged with `Action::destructive()` (the built-in delete, force delete and detach actions are; the colour has no part in it); it is refused unless the resource allows destructive operations, and `describe_resource` marks it `destructive: true` with `available: false`. Soft-deleted models: `delete_record` moves a record to the trash, the `restore` action brings it back and `force_delete` removes it for good (destructive); list trashed rows with the `trashed` filter (`with` or `only`). The model is told to confirm destructive calls with the user.

## Custom tools

```rust
use laravel_admin::{McpTool, ToolSchema};

panel.mcp_tool(
    McpTool::make("greet")
        .description("Greets someone by name.")
        .read_only()
        .schema(ToolSchema::object().string("name", "Who to greet").required(["name"]))
        .typed_handler(|cx, input: Greeting| async move {
            let owner = cx.user().await?.map(|user| user.name);
            Ok(json!({ "greeting": format!("Hello {}", input.name), "owner": owner }))
        }),
)
```

The `schema` is the single source of truth: it is advertised to the client and enforced before the handler runs (required properties, types and `one_of` options), and a violation becomes `validation_failed` with `fields`. `typed_handler` then deserializes the arguments into any `serde::Deserialize` type; `handler(|cx, args| ..)` gets the raw map instead.

| Item | Purpose |
| --- | --- |
| `McpTool::make(name)` | `description`, `schema(ToolSchema)`, `read_only()`, `without_tenant()`, `handler(\|cx, args\| ..)`, `typed_handler(\|cx, input: T\| ..)` |
| `ToolSchema::object()` | `string`, `integer`, `number`, `boolean`, `one_of(name, values, description)`, `property_schema(name, json)`, `required([..])` |
| `McpContext` | `request()`, `token()` (`None` when the in-panel assistant calls the tool), `user().await?`, `tenant::<T>()` |
| `.input::<T>()` | Older form: a `ValidatesRequest` type validates the input with the framework's rules. Its rules are not introspectable, so you still write a matching `.schema(..)` for the client; prefer `schema` + `typed_handler`. |

A tool without `read_only()` counts as a write: read-only tokens do not see it. The handler returns a `serde_json::Value`, sent as `structuredContent`. A tool registered with `mcp_tool` enables MCP.

## Audit

Every MCP write (create, update, delete, actions, attach, detach) is recorded in `admin_activity` with the token's name, the acting user and the tenant, whether or not `activity_log()` is enabled; with it the Activity page shows them with an MCP badge. See [Access tokens and activity log](access-tokens-and-activity-log.md).

## Tenancy

With tenancy, every tool takes a `tenant` argument (the tenant's slug), unless the URL already contains it: with path tenancy `POST {path}/{tenant}/mcp` pins the tenant. With domain tenancy use the tenant's host. Custom tools get the `tenant` argument too unless built with `without_tenant()`. The token's user must be allowed into the tenant (`Tenant::can_access_tenant`).

## Gotchas

- **Export and import are not available over MCP.** Their actions are not listed, nor are the built-in view and edit links.
- `list_records` follows the table's pagination: numbered tables take `page`, cursor tables take `cursor` from the previous `pagination.nextCursor`.
- Tokens work only on the panel they were issued for.
- `describe_resource` schemas are cached per resource and tenant column for the life of the process.
