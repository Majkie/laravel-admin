# Multiple panels

One application can serve several panels, each with its own resources, navigation, authentication and tenancy.

```rust
providers.add(
    AdminServiceProvider::new(|panel| panel.path("/admin").resource::<PostResource>())
        .panel(|panel| {
            panel
                .id("app")
                .path("/app")
                .name("Portal")
                .guest()
                .resource::<TaskResource>()
        }),
);
```

Separate `providers.add(AdminServiceProvider::new(..))` calls work the same way. The playground's second panel is `src/admin/portal.rs`.

## Rules

| Item | Rule |
| --- | --- |
| `id` | The default is `admin`, which keeps its URLs, session keys, channel names and stored data. Every other panel needs its own `id`. |
| Location | Every other panel needs a `path` or a `domain`. |
| Duplicates | A duplicate id or location panics while the application boots. |

Per panel: resources, pages, widgets, navigation, auth model and mode, tenancy, theme, MCP endpoint and notifications.

Namespaced by panel id: access tokens (`admin_access_tokens.panel`), upload tokens, notification inboxes and broadcast channels (`laravel-admin.panel.{id}.notifications.{user}`), the login redirect and last-tenant session keys, and token reveal cache keys.

## Addressing another panel

```rust
AccessToken::issue(user.id, "Claude").panel("app").create().await?;
Notification::make().title("Hi").panel("app").send_to(&user).await?;
```

`Panels`, resolved from the container, lists the booted panels (`all()`, `get(id)`, `find(Option<&str>)`, `fallback()`).

The frontend reads `admin.id` and `admin.path` from the shared props; no URL is hardcoded, so one frontend bundle serves every panel.

## Gotchas

- Panels that share a user model share its session guard: signing in to one signs the same account in to the other. Only the post-login redirect and the last-tenant keys are per panel.
- Each panel has its own tenant setting; one may be tenant-scoped while another is not.
- Routes are claimed per panel at boot; two panels cannot register the same path.
