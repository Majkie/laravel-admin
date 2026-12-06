# Notifications

A `Notification` is built once and delivered in up to three ways: as a toast on the next page (flash), into a user's stored inbox (the bell in the header), and live to open browsers (broadcast).

```rust
use laravel_admin::{Notification, NotificationAction};

Notification::make()
    .title("Post published")
    .body("It is live on the site.")
    .success()
    .action(NotificationAction::make("View post").url("/admin/posts/1"))
    .send()?;
```

| Method | Delivers |
| --- | --- |
| `send()` | Flashes a toast to the session. Needs no request argument (call it from a handler, a hook or an action's handler), is synchronous, and panics outside a request or command context. Several in one request all show, in order. |
| `send_to(&user)`, `send_to_many(&users)`, `send_to_ids(ids)` | Stores it in each user's inbox. Needs `database_notifications`. Also pushed live when the panel broadcasts. |
| `broadcast_to(&user)`, `broadcast_to_many(&users)`, `broadcast_to_ids(ids)` | Pushes it live as a toast only; nothing is stored. A no-op unless the panel broadcasts. |

| Builder | Purpose |
| --- | --- |
| `title(text)`, `body(text)` | Text. |
| `success()`, `info()`, `warning()`, `danger()`, `status(NotificationStatus)` | Colour and default icon. |
| `icon(name)` | A name from the frontend icon registry. |
| `duration(Duration)`, `persistent()` | Toast lifetime; stored notifications ignore it. |
| `action(a)`, `actions([..])` | Buttons: `NotificationAction::make(label)` with `url(..)`, `mark_as_read()`, `open_in_new_tab()`. |
| `panel(id)` | Deliver to another panel's inbox (default: the current or only panel). |

An action's handler that calls `send()` replaces the action's default message. `Action::success_notification(Notification)` sets a fixed one.

## Database notifications (the bell)

```rust
panel
    .user(|request| async move {
        let user: Option<User> = request.user().await?;
        Ok(user.map(|user| AdminUser::new(user.name).id(user.id)))
    })
    .database_notifications()
```

Run `laravel migrate` (the panel registers the `admin_notifications` migration). The panel needs to know whose inbox to show, so `Panel::user` (or `login::<U>()`) must return an `AdminUser` with an `id` equal to the user model's `auth_id`; without one the bell is hidden and the endpoints answer 403.

The unread count costs one query per full page load. The list loads when the bell opens, 15 at a time, from `GET {path}/notifications`. Users can mark as read and clear.

```rust
let users = User::all().await?;
Notification::make().title("Maintenance tonight").warning().send_to_many(&users).await?;
```

### Polling

```rust
panel.database_notifications_polling(Duration::from_secs(30))
```

Enables the inbox and has the browser ask for new notifications at that interval while the tab is visible. Without it the count refreshes with each page visit.

## Broadcast (Reverb)

```rust
panel.database_notifications_broadcast()
```

This enables the inbox and pushes every stored notification, and every `broadcast_to`, to the user's browser as it happens. It also turns on polling at 30 seconds as a fallback unless you set another interval with `database_notifications_polling` (call that first or after; either order keeps broadcast on).

Setup, using the framework's broadcasting (see its Broadcasting and WebSockets guides):

1. Add the `reverb` feature to your `laravel-rust` dependency in `Cargo.toml` for the local server.
2. In `.env`: `BROADCAST_CONNECTION=reverb`, `REVERB_APP_ID`, `REVERB_APP_KEY`, `REVERB_APP_SECRET`, `REVERB_HOST`, `REVERB_PORT`, `REVERB_SCHEME`.
3. Run the app, a queue worker (broadcasts are published through the queue) and `laravel reverb:start`.
4. The npm package already depends on `laravel-echo` and `pusher-js`. The panel sends the browser the Reverb key, endpoint and channel as shared props, so no `VITE_REVERB_*` variables are needed for the panel itself.

The panel authorizes the private channel at `POST {path}/broadcasting/auth`. Channels are `laravel-admin.notifications.{user}` for the default panel, `laravel-admin.panel.{id}.notifications.{user}` for another panel, and with tenancy `.{tenant}.{user}` is added so a user hears only the tenant they have open. A user can only join their own channel.

If the default broadcast connection is not Reverb (for example `log`, as in the playground's `.env`), nothing is pushed and the browser falls back to polling.

## Gotchas

- `send()` flashes into the session: it shows on the user's next page, not live. Use `send_to` plus broadcast for other users.
- `send_to` identifies users by `auth_id`; `AdminUser::id` must return the same value as a string, or the bell is empty.
- `Notification::panel("app")` addresses another panel's inbox; panels have separate inboxes and channels.
