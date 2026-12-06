use std::sync::Arc;
use std::time::Duration;

use laravel::broadcast::{self, Channels, Member};
use laravel::http::Request;
use laravel::inertia::{self, Prop};
use laravel::routing::Params;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::notification::broadcast::{connected, connection, escape, unescape};
use crate::panel::navigation::{AdminUser, Candidate};
use crate::panel::registry::Panels;
use crate::panel::{Entry, Panel};
use crate::resource::relation::Relation;
use crate::resource::{ErasedResource, Resource, key_of};

const EVENT: &str = "resource.changed";
const DEFAULT_POLLING: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy)]
pub struct LiveOptions {
    pub(crate) polling: Option<Duration>,
    pub(crate) presence: bool,
}

impl Default for LiveOptions {
    fn default() -> Self {
        Self {
            polling: Some(DEFAULT_POLLING),
            presence: true,
        }
    }
}

impl LiveOptions {
    #[must_use]
    pub fn polling(mut self, interval: Duration) -> Self {
        self.polling = Some(interval);
        self
    }

    #[must_use]
    pub fn without_polling(mut self) -> Self {
        self.polling = None;
        self
    }

    #[must_use]
    pub fn without_presence(mut self) -> Self {
        self.presence = false;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Created,
    Updated,
    Deleted,
    Changed,
}

impl Op {
    fn name(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Deleted => "deleted",
            Self::Changed => "changed",
        }
    }
}

pub struct LiveUpdates;

impl LiveUpdates {
    pub async fn created<R: Resource>(model: &R::Model) {
        announce::<R>(Op::Created, key_of(model).as_deref()).await;
    }

    pub async fn updated<R: Resource>(model: &R::Model) {
        announce::<R>(Op::Updated, key_of(model).as_deref()).await;
    }

    pub async fn deleted<R: Resource>(model: &R::Model) {
        announce::<R>(Op::Deleted, key_of(model).as_deref()).await;
    }

    pub async fn refresh<R: Resource>() {
        announce::<R>(Op::Changed, None).await;
    }
}

async fn announce<R: Resource>(op: Op, key: Option<&str>) {
    let Ok(panels) = laravel::resolve::<Panels>().await else {
        return;
    };
    let slug = R::slug();
    for panel in panels.all() {
        if panel.broadcasts_live() && panel.find_resource(&slug).is_some() {
            send(&panel, &slug, key, op).await;
        }
    }
}

fn prefix(panel: &Panel) -> String {
    if panel.panel_id() == crate::access::tokens::DEFAULT_PANEL {
        "laravel-admin.live".to_owned()
    } else {
        format!("laravel-admin.panel.{}.live", escape(panel.panel_id()))
    }
}

fn scope(panel: &Panel) -> Option<String> {
    let prefix = prefix(panel);
    if panel.tenancy().is_none() {
        return Some(prefix);
    }
    crate::tenancy::active_slug().map(|tenant| format!("{prefix}.{}", escape(&tenant)))
}

pub(crate) fn channel(panel: &Panel, slug: &str) -> Option<String> {
    scope(panel).map(|scope| format!("{scope}.{}", escape(slug)))
}

fn presence_channel(panel: &Panel, slug: &str, key: &str) -> Option<String> {
    channel(panel, slug).map(|channel| format!("{channel}.{}", escape(key)))
}

async fn send(panel: &Panel, slug: &str, key: Option<&str>, op: Op) {
    let Some(channel) = channel(panel, slug) else {
        return;
    };
    let payload = json!({ "resource": slug, "key": key, "op": op.name() });
    if let Err(error) = broadcast::private(channel).send(EVENT, payload).to_others().await {
        laravel::report(error);
    }
}

pub(crate) async fn record<R: Resource>(panel: &Panel, op: Op, model: &R::Model) {
    if panel.broadcasts_live() {
        send(panel, &R::slug(), key_of(model).as_deref(), op).await;
    }
}

pub(crate) async fn changed<R: Resource>(panel: &Panel, op: Op, key: Option<&str>) {
    if panel.broadcasts_live() {
        send(panel, &R::slug(), key, op).await;
    }
}

pub(crate) async fn changed_slug(panel: &Panel, slug: &str) {
    if panel.broadcasts_live() {
        send(panel, slug, None, Op::Changed).await;
    }
}

pub(crate) async fn relation_changed<R: Resource>(panel: &Panel, relation: &Relation, owner: &str) {
    if panel.broadcasts_live() {
        send(panel, &relation.slug(), None, Op::Changed).await;
        send(panel, &R::slug(), Some(owner), Op::Changed).await;
    }
}

pub(crate) fn shared(panel: &Panel, navigation: &[Option<Candidate>], user: Option<&AdminUser>) -> Value {
    let Some(options) = panel.live_options() else {
        return Value::Null;
    };
    let mut channels = Map::new();
    let mut badges = Vec::new();
    for (entry, candidate) in panel.entries().iter().zip(navigation) {
        let (Entry::Resource(resource), Some(candidate)) = (entry, candidate) else {
            continue;
        };
        let slug = resource.slug();
        if candidate.badge.is_some() {
            badges.push(slug.clone());
        }
        if let Some(channel) = channel(panel, &slug) {
            channels.insert(slug, channel.into());
        }
    }
    json!({
        "pollInterval": options.polling.and_then(|interval| u64::try_from(interval.as_millis()).ok()),
        "broadcast": connection(panel),
        "channels": channels,
        "badges": badges,
        "member": user.and_then(|user| user.id.clone()),
    })
}

pub(crate) fn page<R: Resource>(panel: &Panel, request: &Arc<Request>, key: Option<&str>) -> Option<Prop> {
    panel.live_options()?;
    let (panel, request, key) = (panel.clone(), Arc::clone(request), key.map(str::to_owned));
    Some(inertia::try_lazy(async move || {
        page_value::<R>(&panel, &request, key.as_deref()).await
    }))
}

async fn page_value<R: Resource>(panel: &Panel, request: &Request, key: Option<&str>) -> laravel::Result<Value> {
    let slug = R::slug();
    let mut channels = Map::new();
    if let Some(channel) = channel(panel, &slug) {
        channels.insert(slug.clone(), channel.into());
    }
    let mut live = Map::new();
    if let Some(key) = key {
        for relation in R::relations() {
            let resource = relation.resource();
            if resource.can_view_any(request).await?
                && let Some(channel) = channel(panel, &resource.slug())
            {
                channels.insert(resource.slug(), channel.into());
            }
        }
        let presence = panel
            .live_options()
            .is_some_and(|options| options.presence && connected())
            .then(|| presence_channel(panel, &slug, key))
            .flatten();
        live.insert(
            "record".into(),
            json!({ "resource": slug, "key": key, "presence": presence }),
        );
    }
    live.insert("channels".into(), channels.into());
    Ok(Value::Object(live))
}

#[derive(Deserialize)]
struct ChannelParams {
    #[serde(default)]
    tenant: Option<String>,
    resource: String,
    #[serde(default)]
    key: Option<String>,
}

pub(crate) fn register(channels: &mut Channels, panel: &Arc<Panel>) {
    let prefix = prefix(panel);
    let scope = if panel.tenancy().is_some() {
        format!("{prefix}.{{tenant}}")
    } else {
        prefix
    };
    let listing = Arc::clone(panel);
    channels.private(
        &format!("{scope}.{{resource}}"),
        move |Params(params): Params<ChannelParams>, request: Request| {
            let panel = Arc::clone(&listing);
            async move { may_list(&panel, params, request).await }
        },
    );
    if panel.live_options().is_some_and(|options| options.presence) {
        let record = Arc::clone(panel);
        channels.presence(
            &format!("{scope}.{{resource}}.{{key}}"),
            move |Params(params): Params<ChannelParams>, request: Request| {
                let panel = Arc::clone(&record);
                async move { join(&panel, params, request).await }
            },
        );
    }
}

struct Seat {
    request: Arc<Request>,
    resource: Arc<dyn ErasedResource>,
    user: Option<AdminUser>,
}

async fn seat(panel: &Panel, params: &ChannelParams, request: Request) -> laravel::Result<Option<Seat>> {
    let request = match params.tenant.as_deref().map(unescape) {
        Some(Some(slug)) => match panel.enter(Some(&slug), request).await {
            Ok(request) => request,
            Err(_) => return Ok(None),
        },
        Some(None) => return Ok(None),
        None => request,
    };
    let Some(resource) = unescape(&params.resource).and_then(|slug| panel.find_resource(&slug)) else {
        return Ok(None);
    };
    let request = Arc::new(request);
    let user = panel.current_user(&request).await?;
    if user.is_none() && !panel.is_guest() {
        return Ok(None);
    }
    Ok(Some(Seat {
        request,
        resource,
        user,
    }))
}

async fn may_list(panel: &Panel, params: ChannelParams, request: Request) -> laravel::Result<bool> {
    match seat(panel, &params, request).await? {
        Some(seat) => seat.resource.can_view_any(&seat.request).await,
        None => Ok(false),
    }
}

async fn join(panel: &Panel, params: ChannelParams, request: Request) -> laravel::Result<Option<Member>> {
    let Some(key) = params.key.as_deref().and_then(unescape) else {
        return Ok(None);
    };
    let Some(seat) = seat(panel, &params, request).await? else {
        return Ok(None);
    };
    let Some(user) = seat.user else {
        return Ok(None);
    };
    let Some(id) = user.id else {
        return Ok(None);
    };
    if !seat.resource.can_view_record(panel, &seat.request, &key).await? {
        return Ok(None);
    }
    Member::new(id.clone(), json!({ "id": id, "name": user.name })).map(Some)
}
