# AI assistant

A panel can show a chat sidebar where the signed-in user talks to an AI model that works the panel for them: finding records, answering questions about the data, and, with the user's approval, changing it. The assistant acts as the signed-in user, through the same validation, policies and tenant scoping as the UI, and uses the same tools as the [MCP server](mcp.md).

```rust
panel
    .login::<User>()
    .ai()
    .resource::<PostResource>()
```

```sh
ANTHROPIC_API_KEY=sk-ant-...
laravel migrate
```

`ai()` needs neither `mcp()` nor access tokens, and it does not expose the MCP endpoint. Conversations are stored in `admin_ai_conversations`, which `ai()` registers a migration for.

## Providers

The provider is the one named by `ADMIN_AI_PROVIDER`, or else the first provider in this table whose key variable is set. Without a key (or, for a provider named in `ADMIN_AI_PROVIDER`, without its key) the assistant stays hidden and the application logs one warning when it boots.

| Provider | `ADMIN_AI_PROVIDER` | Key variable | Default model |
| --- | --- | --- | --- |
| Anthropic | `anthropic` | `ANTHROPIC_API_KEY` | `claude-opus-5-5` |
| OpenAI | `openai` | `OPENAI_API_KEY` | `gpt-6.1-sol` |
| OpenRouter | `openrouter` | `OPENROUTER_API_KEY` | none: set `ADMIN_AI_MODEL` |
| Gemini | `gemini` | `GEMINI_API_KEY` | `gemini-3.8-flash` |
| Groq | `groq` | `GROQ_API_KEY` | none: set `ADMIN_AI_MODEL` |
| Mistral | `mistral` | `MISTRAL_API_KEY` | `mistral-large-latest` |
| DeepSeek | `deepseek` | `DEEPSEEK_API_KEY` | `deepseek-chat` |
| xAI | `xai` | `XAI_API_KEY` | none: set `ADMIN_AI_MODEL` |
| Ollama | `ollama` | none (never detected: set `ADMIN_AI_PROVIDER=ollama`) | none: set `ADMIN_AI_MODEL` |

`ADMIN_AI_MODEL` overrides the default model of any provider. All providers except Anthropic are reached through their OpenAI-compatible API.

## Configuration

```rust
use laravel_admin::{AiProvider, Confirm};

panel.ai_with(|ai| {
    ai.name("Helper")
        .instructions("Our customers are called members. Prices are in euros.")
        .suggestions(["Show me the latest posts", "Which members signed up today?"])
        .confirm(Confirm::Destructive)
        .max_steps(8)
        .rate_limit(10)
        .visible_to(|user, request| async move { Ok(user.email.as_deref() == Some("admin@example.com")) })
})
```

| Method | Effect |
| --- | --- |
| `provider(AiProvider)`, `model(..)` | Choose them in code instead of the environment. `model(..)` takes an id or an `AiModel`; see [Offering several models](#offering-several-models). |
| `models([..])` | Offer several models the user can choose from. |
| `api_key(..)`, `base_url(..)` | The key, and another endpoint such as a proxy or a self-hosted server. |
| `name(..)` | What the assistant is called in the sidebar and in its instructions. Default `Assistant`. |
| `instructions(..)` | Text added to the end of the system prompt, such as your domain's vocabulary. |
| `suggestions([..])` | Prompts offered in an empty conversation. |
| `read_only()` | The assistant cannot write: it is not offered the write tools. |
| `confirm(Confirm)` | `Writes` (default) asks before any write; `Destructive` asks only before destructive operations. |
| `max_steps(n)` | How many model replies the assistant may chain after one user message before it pauses and lets the user continue. Default 16. |
| `rate_limit(n)` | User messages per minute and user. Default 20. |
| `visible_to(..)` | A gate: users it denies see no sidebar and get 403 from its endpoints. |

## Offering several models

Give the panel a list of models and the user picks one per message from the sidebar.

```rust
use laravel_admin::{AiModel, AiProvider, Effort};

panel.ai_with(|ai| {
    ai.models([
        AiModel::new("claude-opus-5-5")
            .label("Opus")
            .description("Most capable, slower")
            .effort(Effort::High),
        AiModel::new("claude-haiku-5-5").label("Haiku").description("Fast and cheap"),
        AiModel::new("llama3.3").label("Llama (local)").provider(AiProvider::Ollama),
    ])
})
```

- The first model is the default. `ADMIN_AI_MODEL` is ignored when models are configured.
- A model uses the panel's provider unless it names its own with `provider(..)`. `api_key(..)` and `base_url(..)` apply only to models on the panel's provider; a model on another provider reads that provider's key variable and uses its default endpoint.
- A model whose provider has no key is skipped and the application logs a warning for it at boot. The assistant works with the rest, and is hidden only when every model is skipped.
- `effort(..)` (`Low`, `Medium`, `High`, `XHigh`, `Max`) is sent as `output_config.effort` to Anthropic and as `reasoning_effort` to other providers, where `Max` is sent as `xhigh`. The same model id can be listed twice with different efforts.
- The label defaults to the model id. An entry that repeats an earlier model id and effort is ignored.
- The choice applies from the user's next message, and a conversation can change model midway. A model the panel no longer offers falls back to the default.

## What the assistant can do

The assistant uses the MCP tools (`list_resources`, `describe_resource`, `list_records`, `get_record`, `create_record`, `update_record`, `delete_record`, `run_action`, `run_bulk_action`, `attach_records`, `detach_records`, and the panel's [custom tools](mcp.md#custom-tools)), plus three tools only the assistant has: `show_records` shows the user a table of records inside the chat, `suggest_edits` proposes values for the form the user has open, and `show_widget` puts a dashboard widget into the chat. The interface renders them, so the model does not repeat the rows or figures in text.

The records table in the chat can be sorted and searched by the user, and lists the filters the model applied.

What it may do is decided by `Resource::mcp(..)` exactly as for MCP clients: `disabled()` hides a resource from it, `only([..])` and `read_only()` narrow its operations, and delete, detach and destructive actions need `allow_destructive()`. See [Per-resource control](mcp.md#per-resource-control). Everything also passes through the resource's `can_*` hooks and policies for the signed-in user.

With path tenancy the assistant works in the tenant of the page it is opened on; it cannot pass another tenant.

It does not offer export or import, and it cannot upload files.

## Suggested edits

When the user has a create or edit form open, `suggest_edits` lets the assistant propose values for it instead of saving them. Nothing is written: the chat shows a review card with each field's old and new value, the user applies them to their unsaved draft, and saves through the normal form, so validation and policies run as always. It never needs approval and is offered even with `read_only()`.

- It takes `resource`, `key` (omit it for the create form), `changes` (field name to new value) and an optional `note`.
- The user must be allowed to update the record, or to create for the create form, and the resource must be available to the assistant. A field name the form does not have, or cannot be written (uploads), is refused with the list of valid names so the model can correct itself.
- The values are not validated until the user saves the form.

## Showing widgets

When the panel has dashboard widgets (`widgets(..)`, `scoped_widgets(..)` or `widget(LazyWidget)`), `show_widget` puts one of them into the chat for a figure or chart the dashboard already has. The application loads the widget for the signed-in user and the model never sees its data. Without `widget` the tool lists the widgets and the dashboard filters. It takes `widget`, `filters` (dashboard filter name to value, as the filter bar applies them) and an optional `title`.

- Lazy widgets are found by their name and honour `visible_when`; other widgets by `Widget::name`. A widget with `visible(false)` does not exist.
- Table widgets cannot be shown: the model is told to use `show_records`.
- The interface fetches the widget from `{panel}/-/ai/widgets/{widget}?filters[period]=last_30_days`, which answers like the records endpoint (403 without a user or when `visible_to` denies, 404 for a widget that does not exist or is not visible).

## Approvals

With the default `Confirm::Writes`, a tool call that changes data is not run until the user approves it in the sidebar. The server decides whether a call needs approval from the operation, not from what the browser says, so a tampered request cannot run a write that was not approved. A rejected call, or a new message sent while a call waits, is reported to the model as declined. Reads run at once.

## Activity log

Changes made through the assistant are recorded with source `ai` and the signed-in user as actor, when the panel has `activity_log()`.

## Storage

Each conversation belongs to one panel, user and tenant, and nobody else can read, continue or delete it. A conversation is stored as it happens, so reloading the page continues where it stopped. The sidebar lists the user's 30 most recent conversations. Messages, including tool results, are stored as JSON in `admin_ai_conversations`.

## Limits

- One model reply per request: the browser sends the next request when the reply asked for tools, so a long chain is many short requests.
- The system prompt does not contain the date, the page or anything else that changes during a conversation. The page the user is on is sent with each message as a short context block: its URL and title, the resource and record, the table's search, filters and selection, and on a create or edit form the user's unsaved draft (at most 60 fields, each value cut to 500 characters, the block to 8000), with the fields the user edited marked.
- No export, import or file uploads.
- Tool results are sent to the model provider you configured. Do not enable the assistant for data you may not share with it.

## Custom tools

Custom MCP tools also run for the assistant, so `McpContext::token()` returns `Option<&AccessToken>`: it is `None` when the assistant calls the tool. Use `user()` to find out who is acting.
