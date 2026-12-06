# Live updates and presence

Open pages stay current. When someone saves, deletes or runs an action on a record, every other browser showing that resource reloads what changed, and a record's edit and view pages show who else has it open.

```rust
panel.live().resource::<PostResource>()
```

`live()` turns it on for every resource of the panel. There is nothing to add per resource. A panel that does not call it does no work for any of this: no queries, no events, no props.

| Option | Effect |
| --- | --- |
| `live_with(\|live\| live.polling(Duration::from_secs(10)))` | Ask for changes every 10 seconds instead of every 30. |
| `.without_polling()` | No polling fallback. Pages only update while the socket is connected. |
| `.without_presence()` | No "who else is here" channels. |

```rust
panel.live_with(|live| live.polling(Duration::from_secs(10)).without_presence())
```

## What updates live

The panel publishes a `resource.changed` event after every write it performs:

- create, update and delete of a record, from the forms, the delete button and the "create option" dialogs of relationship selects;
- row, bulk and header actions, inline table edits, reordering, restore and force delete;
- attach, detach and the other actions of a relation manager (the related resource changes, and so does the owner);
- imports, once when the import finishes;
- everything the MCP server and the AI assistant write.

Bulk and many-row actions send one event, not one per row. The browser that made the change does not receive its own event (the panel sends `X-Socket-ID` and the event leaves that tab out).

What reloads depends on the page: an index reloads its `table` and `widgets` props, an edit page `values`, `version` and `relations`, a view page its record props and `relations`, and the shared `admin` prop reloads when a resource with a navigation badge changes. Saving over a change someone else made is still caught by the [version check](resources.md).

## Polling fallback

Without Reverb, or while the socket is down, pages ask the server for changes at the polling interval (30 seconds by default) while the tab is visible. Polling alone needs no setup beyond `live()`. The panel uses Reverb only when the application's default broadcast connection is `reverb`, the same rule as [notifications](notifications.md#broadcast-reverb); with `log` or `discard` it polls.

## Presence

On a record's edit and view pages, a presence channel shows the other users who have the same record open. Members are `{ "id": "<user id>", "name": "<name in the user menu>" }`, which is what `Panel::user` returns, so `AdminUser::id` must be set. Presence needs Reverb; with polling alone no one is shown as present.

## Setup

Broadcasting needs the same setup as notifications: the `reverb` feature, `BROADCAST_CONNECTION=reverb` with the `REVERB_*` variables, a queue worker (events are published through the queue, so a slow or unreachable Reverb never slows or fails a write; failures are reported and ignored) and `laravel reverb:start`. See [Notifications](notifications.md#broadcast-reverb) and the framework's Broadcasting guide. The panel authorizes its channels at the same `POST {path}/broadcasting/auth` as notifications.

## Channels

| Channel | Name | Who may join |
| --- | --- | --- |
| Resource (private) | `laravel-admin.live.{resource}` | Users for whom `can_view_any` allows the resource. |
| Record (presence) | `laravel-admin.live.{resource}.{key}` | Users for whom `can_view` allows the record. |

Another panel uses `laravel-admin.panel.{id}.live` as the prefix. With tenancy the tenant slug follows the prefix (`laravel-admin.live.acme.posts`), and joining requires membership of that tenant. Names are escaped like the notification channel names.

## Privacy

The event carries no record data, ever:

```json
{ "resource": "posts", "key": "42", "op": "updated" }
```

`op` is `created`, `updated`, `deleted` or `changed` (the rows are unknown or many, and `key` is null). Browsers reload through the normal pages, so every policy, scope and tenant filter still applies to what they see.

## Publishing from your own code

Writes the panel does not perform (a queued job, a listener, your own handler) announce themselves with `LiveUpdates`, with the resource type as the parameter:

```rust
use laravel_admin::LiveUpdates;

LiveUpdates::created::<PostResource>(&post).await;
LiveUpdates::updated::<PostResource>(&post).await;
LiveUpdates::deleted::<PostResource>(&post).await;
LiveUpdates::refresh::<PostResource>().await;
```

`refresh` sends a `changed` event with no key, for many or unknown rows. All four do nothing unless a panel that serves the resource has `live()` on and broadcasts, never fail, and need the application context (a handler, job or command). On a panel with tenants they publish to the active tenant's channel, so call them inside a tenant context; outside one they send nothing, and the polling fallback catches up.

The type is `LiveUpdates` because `Live` already names the form field trigger.

## Gotchas

- Imports that run on a queue worker publish nothing on a panel with tenants, because the job has no active tenant; polling catches up.
- A resource's navigation badge refreshes live only when it has a badge at the moment the page loads.
- Actions that only read (an export, say) still send a `changed` event; the cost is one reload on other tabs.
