# Access tokens and the activity log

Access tokens let a program act as a panel user over [MCP](mcp.md). The activity log records what users and tokens changed.

```rust
panel
    .login::<User>()
    .access_tokens()
    .activity_log()
```

Run `laravel migrate`. Two items appear in the navigation: **Access tokens** (`{path}/access-tokens`) and **Activity** (`{path}/activity`).

## Access tokens

Each user creates tokens for themselves on the Access tokens page: a name, an optional "Read-only" flag, an optional limit to some resources, and an optional expiry. The secret (`lpa_` followed by 40 random characters) is shown once through a reveal link that is valid for five minutes; only its SHA-256 hash and a short prefix are stored. Users can revoke their own tokens.

A token is sent as `Authorization: Bearer lpa_...`. It acts as its owner and is bound by the same permissions and validation as the UI. Tokens belong to one panel (`admin_access_tokens.panel`); another panel rejects them.

### Issuing from code

```rust
use laravel_admin::tokens::AccessToken;

let issued = AccessToken::issue(user.id, "Claude")
    .read_only()
    .resources(["posts", "tags"])
    .expires_in(Duration::from_secs(60 * 60 * 24 * 30))
    .create()
    .await?;
let secret = issued.plain_text;
```

| `NewAccessToken` method | Purpose |
| --- | --- |
| `panel(id)` | The panel the token works on; default `admin`. |
| `read_only()` | No write tools. |
| `resources([slugs])` | Only these resources are visible; empty means all. |
| `expires_at(Timestamp)`, `expires_in(Duration)` | Expiry. |
| `create()` | Returns `IssuedToken { token, plain_text }`; `plain_text` is not stored. |

Other functions in `laravel_admin::tokens`: `authenticate(request)`, `authenticate_for(panel, request)`, `authenticate_secret(secret)`, `list(user_id)`, `list_for(panel, user_id)`, `revoke(user_id, id)`, `hash(secret)`. An `AccessToken` has `can_write()`, `allows_resource(slug)`, `resource_slugs()` and `is_expired()`. `last_used_at` is updated at most once a minute.

### Who may have tokens

```rust
panel.access_tokens_allowed_for(|user, request| async move {
    Ok(user.email.ends_with("@example.com"))
})
```

The closure receives the `AdminUser` and the request and gates the Access tokens page and token creation. Calling it also enables `access_tokens()`. Without it, every signed-in user may create tokens. `Panel::mcp()` also needs tokens to authenticate, so enabling MCP registers the migrations even when you did not call `access_tokens()`; call `access_tokens()` to give users the page.

## Activity log

`activity_log()` records the panel's writes in `admin_activity` and adds the Activity page:

| Operation | Entry |
| --- | --- |
| create | the values that were saved |
| update | `changes`: each changed field with `from` and `to` (without `updated_at`) |
| delete | the record's fields |
| an action or column edit | the action's name and input; an inline column edit is an `update` with the column |

Each entry has the actor (id and name), the resource, the record key, the operation, a JSON payload, the tenant, the panel, and whether it came from the UI or MCP (with the token's name). Values whose field names contain `password`, `secret`, `token` or `hash` are replaced by `[redacted]`.

By default the page shows a user their own activity, filtered to the panel and tenant. Let some users see everyone's:

```rust
panel.activity_log_visible_to(|user, _request| async move { Ok(user.email == "admin@example.com") })
```

This also enables `activity_log()`. The page is a table of entries with resource, operation and source (panel or MCP) filters.

### MCP writes are always audited

Over MCP, every write (create, update, delete, actions, attach, detach) is recorded with the token as the source, whether or not `activity_log()` is on. A failure to write the entry is reported but does not fail the call. Without `activity_log()` there is no page to read them on.

### Writing entries yourself

```rust
use laravel_admin::activity::{NewActivity, Source};

NewActivity::ui("posts", "export").key(post.id).payload(json!({ "rows": 3 })).record().await?;
```

`NewActivity::ui(resource, operation)`, `::mcp(&token, resource, operation)` and `::new(Source, resource, operation)` take `actor(id)`, `actor_name(name)`, `key(k)`, `tenant(k)`, `payload(json)`, then `record()`. The tenant and panel default to the current ones.

## Gotchas

- The activity page's actor filter depends on `AdminUser::id`; a panel whose `user` loader returns no id shows an empty log (and the inbox, tokens and saved views also need it).
- Redaction matches names, not values: a secret stored under another name is logged.
- Only create, update, delete, actions and inline edits go through the log. A custom handler that writes outside those paths must call `NewActivity` itself.
