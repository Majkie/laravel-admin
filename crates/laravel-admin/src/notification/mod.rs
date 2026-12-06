//! Notifications: toasts shown on the next page, and an inbox stored per user.
//!
//! A [`Notification`] is built once and delivered two ways:
//!
//! - [`send`](Notification::send) flashes it to the session, and the next page shows it as a toast.
//!   Several notifications may be sent in one request, and an action's handler may send its own, which
//!   replaces the action's default message.
//! - [`send_to`](Notification::send_to) stores it for a user, who finds it in the bell of the panel's
//!   header. The panel opts in with [`Panel::database_notifications`](crate::Panel::database_notifications).
//!
//! ```ignore
//! use laravel_admin::{Notification, NotificationAction};
//!
//! // A toast with a link, flashed from any handler or action.
//! Notification::make()
//!     .title("Post published")
//!     .body("It is live on the site.")
//!     .success()
//!     .action(NotificationAction::make("View").url("/posts/1"))
//!     .send()?;
//!
//! // The same notification in a user's inbox, for the bell.
//! Notification::make().title("Your post went live").info().send_to(&author).await?;
//! ```

use std::sync::Arc;
use std::time::Duration;

use laravel::auth::Authenticatable;
use laravel::context;
use laravel::http::Json;
use laravel::inertia;
use laravel::model::{create, model, row};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::notification::broadcast as live;
use crate::panel::Panel;

pub(crate) mod broadcast;

/// The context key that collects the notifications flashed during a request.
const FLASHED: &str = "laravel_admin.notifications";

pub(crate) const WITHOUT_INERTIA: &str = "laravel_admin.without_inertia";

/// How many notifications one request of the inbox returns.
const PAGE_SIZE: usize = 15;

/// What a notification says about its subject; it picks the colour and the default icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationStatus {
    Success,
    Info,
    Warning,
    Danger,
}

/// A link of a notification, shown as a button next to its text.
///
/// ```ignore
/// NotificationAction::make("View post").url("/admin/posts/1").mark_as_read()
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationAction {
    label: String,
    url: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    mark_as_read: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    new_tab: bool,
}

impl NotificationAction {
    #[must_use]
    pub fn make(label: impl Into<String>) -> Self {
        Self {
            label: crate::i18n::lang::label(&label.into()),
            url: String::new(),
            mark_as_read: false,
            new_tab: false,
        }
    }

    /// Where the button goes.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }

    /// Marks a stored notification as read when the button is used.
    #[must_use]
    pub fn mark_as_read(mut self) -> Self {
        self.mark_as_read = true;
        self
    }

    /// Opens the link in a new tab.
    #[must_use]
    pub fn open_in_new_tab(mut self) -> Self {
        self.new_tab = true;
        self
    }
}

/// A message for the user: a title, an optional body, a status and links.
///
/// See the [module docs](self) for how to deliver one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status: Option<NotificationStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    /// How long a toast stays, in milliseconds. Without it the toast uses the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    persistent: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    actions: Vec<NotificationAction>,
    #[serde(skip)]
    panel: Option<String>,
}

impl Notification {
    #[must_use]
    pub fn make() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn panel(mut self, panel: impl Into<String>) -> Self {
        self.panel = Some(panel.into());
        self
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = crate::i18n::lang::label(&title.into());
        self
    }

    /// The text under the title.
    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(crate::i18n::lang::label(&body.into()));
        self
    }

    #[must_use]
    pub fn status(mut self, status: NotificationStatus) -> Self {
        self.status = Some(status);
        self
    }

    #[must_use]
    pub fn success(self) -> Self {
        self.status(NotificationStatus::Success)
    }

    #[must_use]
    pub fn info(self) -> Self {
        self.status(NotificationStatus::Info)
    }

    #[must_use]
    pub fn warning(self) -> Self {
        self.status(NotificationStatus::Warning)
    }

    #[must_use]
    pub fn danger(self) -> Self {
        self.status(NotificationStatus::Danger)
    }

    /// An icon by the name the frontend's icon registry knows, such as `check`. Without it the status
    /// picks one.
    #[must_use]
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    /// How long a toast stays on screen. Stored notifications ignore it.
    #[must_use]
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(u64::try_from(duration.as_millis()).unwrap_or(u64::MAX));
        self
    }

    /// Keeps a toast on screen until the user dismisses it.
    #[must_use]
    pub fn persistent(mut self) -> Self {
        self.persistent = true;
        self
    }

    #[must_use]
    pub fn action(mut self, action: NotificationAction) -> Self {
        self.actions.push(action);
        self
    }

    #[must_use]
    pub fn actions(mut self, actions: impl IntoIterator<Item = NotificationAction>) -> Self {
        self.actions.extend(actions);
        self
    }

    /// Notes in the title how many of the records the action skipped, and turns the status to a warning.
    pub(crate) fn skipped(mut self, skipped: usize, total: usize) -> Self {
        self.title = crate::i18n::lang::trans_with(
            "notification.skipped",
            [
                ("title", self.title.clone()),
                ("skipped", skipped.to_string()),
                ("total", total.to_string()),
            ],
        );
        self.warning()
    }

    /// Flashes the notification, so the next page shows it as a toast. It needs no request: call it
    /// from a handler, a resource hook, or an action's handler. Notifications sent during one request
    /// all show, in order.
    ///
    /// # Errors
    ///
    /// Fails when the flash data cannot be stored.
    ///
    /// # Panics
    ///
    /// Panics outside a request or command context.
    pub fn send(self) -> laravel::Result<()> {
        let mut flashed: Vec<Self> = context::get_hidden(FLASHED).unwrap_or_default();
        flashed.push(self);
        context::add_hidden(FLASHED, &flashed);
        if context::get_hidden::<bool>(WITHOUT_INERTIA).unwrap_or(false) {
            return Ok(());
        }
        inertia::flash("notifications", &flashed)
    }

    /// Stores the notification in the inbox of `user`, which the panel shows in its header. The
    /// panel must identify its user with the same id: see [`AdminUser::id`](crate::AdminUser::id).
    ///
    /// # Errors
    ///
    /// Fails when the notification cannot be stored.
    pub async fn send_to<U: Authenticatable>(self, user: &U) -> laravel::Result<()> {
        self.send_to_many([user]).await
    }

    /// Stores the notification for each of `users` with one insert.
    ///
    /// ```ignore
    /// Notification::make().title("Maintenance tonight").warning().send_to_many(&admins).await?;
    /// ```
    ///
    /// # Errors
    ///
    /// Fails when the notifications cannot be stored.
    pub async fn send_to_many<'a, U: Authenticatable>(
        self,
        users: impl IntoIterator<Item = &'a U>,
    ) -> laravel::Result<()> {
        self.send_to_ids(users.into_iter().map(|user| key(&user.auth_id())))
            .await
    }

    /// Stores the notification for the users with these ids, for when the models are not at hand.
    ///
    /// # Errors
    ///
    /// Fails when the notifications cannot be stored.
    pub async fn send_to_ids<I: ToString>(self, ids: impl IntoIterator<Item = I>) -> laravel::Result<()> {
        let data = serde_json::to_value(&self)?;
        let ids: Vec<String> = ids.into_iter().map(|id| id.to_string()).collect();
        if ids.is_empty() {
            return Ok(());
        }
        let (panel_id, panel) = target_panel(self.panel.as_deref()).await;
        let Some(panel) = panel else {
            let rows: Vec<_> = ids
                .into_iter()
                .map(|id| {
                    row!(DatabaseNotification {
                        notifiable_id: inbox_key(&panel_id, &id),
                        data: data.clone()
                    })
                })
                .collect();
            return DatabaseNotification::insert(rows).await.map(|_| ());
        };
        for id in ids {
            let stored = create!(DatabaseNotification {
                notifiable_id: inbox_key(&panel_id, &id),
                data: data.clone()
            })
            .await?;
            if let Some(channel) = live::active_channel(&panel, &id) {
                live::publish(&channel, live::CREATED, json!({ "notification": stored.json() })).await?;
            }
        }
        Ok(())
    }

    pub async fn broadcast_to<U: Authenticatable>(self, user: &U) -> laravel::Result<()> {
        self.broadcast_to_many([user]).await
    }

    pub async fn broadcast_to_many<'a, U: Authenticatable>(
        self,
        users: impl IntoIterator<Item = &'a U>,
    ) -> laravel::Result<()> {
        self.broadcast_to_ids(users.into_iter().map(|user| key(&user.auth_id())))
            .await
    }

    pub async fn broadcast_to_ids<I: ToString>(self, ids: impl IntoIterator<Item = I>) -> laravel::Result<()> {
        let (_, panel) = target_panel(self.panel.as_deref()).await;
        let Some(panel) = panel else {
            return Ok(());
        };
        let mut notification = serde_json::to_value(&self)?;
        if let Value::Object(fields) = &mut notification {
            fields.insert("createdAt".into(), json!(laravel::now()));
        }
        for id in ids {
            if let Some(channel) = live::active_channel(&panel, &id.to_string()) {
                live::publish(&channel, live::BROADCAST, json!({ "notification": notification })).await?;
            }
        }
        Ok(())
    }
}

async fn target_panel(requested: Option<&str>) -> (String, Option<Arc<Panel>>) {
    let found = match laravel::resolve::<crate::panel::registry::Panels>().await {
        Ok(panels) => panels.find(requested),
        Err(_) => None,
    };
    let id = found
        .as_ref()
        .map(|panel| panel.panel_id().to_owned())
        .or_else(|| requested.map(str::to_owned))
        .unwrap_or_else(crate::panel::registry::default_id);
    (id, found.filter(|panel| panel.broadcasts_notifications()))
}

pub(crate) fn inbox_key(panel: &str, user: &str) -> String {
    if panel == crate::access::tokens::DEFAULT_PANEL {
        user.to_owned()
    } else {
        format!("{panel}:{user}")
    }
}

/// Whether a notification was flashed during this request.
pub(crate) fn flashed_messages() -> Vec<String> {
    context::get_hidden::<Vec<Notification>>(FLASHED)
        .unwrap_or_default()
        .into_iter()
        .map(|notification| match notification.body {
            Some(body) => format!("{} {body}", notification.title),
            None => notification.title,
        })
        .collect()
}

pub(crate) fn flashed() -> bool {
    context::get_hidden::<Vec<Notification>>(FLASHED).is_some_and(|flashed| !flashed.is_empty())
}

/// The key a user's inbox is stored under: the id as text, whether it is a number or a string.
pub(crate) fn key(id: &impl Serialize) -> String {
    match serde_json::to_value(id) {
        Ok(Value::String(id)) => id,
        Ok(id) => id.to_string(),
        Err(_) => String::new(),
    }
}

#[model(table = "admin_notifications")]
pub(crate) struct DatabaseNotification {
    pub id: i64,
    pub notifiable_id: String,
    pub data: Value,
    pub read_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl DatabaseNotification {
    pub(crate) fn json(self) -> Value {
        let mut item = match self.data {
            Value::Object(item) => item,
            _ => serde_json::Map::new(),
        };
        item.insert("id".into(), json!(self.id));
        item.insert("readAt".into(), json!(self.read_at));
        item.insert("createdAt".into(), json!(self.created_at));
        Value::Object(item)
    }
}

/// The inbox of one user.
pub(crate) struct Inbox {
    key: String,
    channel: Option<String>,
}

pub(crate) enum Change {
    Read(Option<i64>),
    Deleted(Option<i64>),
}

impl Inbox {
    pub fn of(user_key: impl Into<String>) -> Self {
        Self {
            key: user_key.into(),
            channel: None,
        }
    }

    pub fn on(mut self, channel: Option<String>) -> Self {
        self.channel = channel;
        self
    }

    pub async fn unread(&self) -> laravel::Result<u64> {
        DatabaseNotification::query()
            .filter(DatabaseNotification::notifiable_id.eq(&self.key) & DatabaseNotification::read_at.is_null())
            .count()
            .await
    }

    /// A page of the newest notifications older than `before`, as `{ data, hasMore, unread }`.
    pub async fn page(&self, before: Option<i64>) -> laravel::Result<Value> {
        let mut query = DatabaseNotification::query().filter(DatabaseNotification::notifiable_id.eq(&self.key));
        if let Some(before) = before {
            query = query.filter(DatabaseNotification::id.lt(before));
        }
        let (mut rows, unread) = laravel::task::try_join!(
            query
                .order_by(DatabaseNotification::id.desc())
                .limit(PAGE_SIZE as u64 + 1)
                .get(),
            self.unread()
        )?;
        let has_more = rows.len() > PAGE_SIZE;
        rows.truncate(PAGE_SIZE);
        Ok(json!({
            "data": rows.into_iter().map(DatabaseNotification::json).collect::<Vec<_>>(),
            "hasMore": has_more,
            "unread": unread,
        }))
    }

    /// The answer of a write: the unread count after it.
    pub async fn changed(&self, change: Change) -> laravel::Result<Json<Value>> {
        let unread = self.unread().await?;
        if let Some(channel) = &self.channel {
            let (event, id) = match change {
                Change::Read(id) => (live::READ, id),
                Change::Deleted(id) => (live::DELETED, id),
            };
            live::publish(channel, event, json!({ "id": id, "unread": unread })).await?;
        }
        Ok(Json(json!({ "unread": unread })))
    }

    /// Marks one notification, or all of the inbox, as read. Another user's id matches nothing.
    pub async fn mark_read(&self, id: Option<i64>) -> laravel::Result<Change> {
        let mut query = DatabaseNotification::query()
            .filter(DatabaseNotification::notifiable_id.eq(&self.key) & DatabaseNotification::read_at.is_null());
        if let Some(id) = id {
            query = query.filter(DatabaseNotification::id.eq(id));
        }
        query.update().read_at(laravel::now()).await?;
        Ok(Change::Read(id))
    }

    /// Deletes one notification, or the whole inbox.
    pub async fn clear(&self, id: Option<i64>) -> laravel::Result<Change> {
        let mut query = DatabaseNotification::query().filter(DatabaseNotification::notifiable_id.eq(&self.key));
        if let Some(id) = id {
            query = query.filter(DatabaseNotification::id.eq(id));
        }
        query.delete().await?;
        Ok(Change::Deleted(id))
    }
}
