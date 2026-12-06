use std::sync::Arc;

use laravel::cache;
use laravel::db::Direction;
use laravel::http::Json;
use laravel::http::Request;
use laravel::inertia::{self, Page};
use laravel::prelude::Redirect;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::access::activity::{ActivityEntry, NewActivity};
use crate::access::tokens::{AccessToken, NewAccessToken};
use crate::action::{Action, DeleteAction};
use crate::form::{CheckboxList, DateTimePicker, Form, TextInput, Toggle};
use crate::notification::Notification;
use crate::page::ErasedPage;
use crate::panel::navigation::AdminUser;
use crate::panel::navigation::NavMeta;
use crate::panel::{Entry, Panel};
use crate::resource::{BoxFuture, allow, render};
use crate::table::{BadgeColumn, BadgesColumn, BooleanColumn, Column, DateColumn, SelectFilter, Table, TextColumn};

pub(crate) const TOKENS_SLUG: &str = "access-tokens";

pub(crate) const ACTIVITY_SLUG: &str = "activity";

const REVEAL_FOR: i64 = 5;

const GROUP: &str = "Settings";

const OPERATIONS: [&str; 5] = ["create", "update", "delete", "attach", "detach"];

pub(crate) struct AccessTokensPage;

pub(crate) struct ActivityPage;

impl ErasedPage for AccessTokensPage {
    fn slug(&self) -> String {
        TOKENS_SLUG.into()
    }

    fn nav(&self) -> NavMeta {
        nav(TOKENS_SLUG, "Access tokens", "key")
    }

    fn visible<'a>(&'a self, _: &'a Request) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async { Ok(true) })
    }

    fn badge<'a>(&'a self, _: &'a Request) -> BoxFuture<'a, laravel::Result<Option<String>>> {
        Box::pin(async { Ok(None) })
    }

    fn show<'a>(&'a self, panel: &'a Panel, request: &'a Arc<Request>) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            let (_, user) = token_user(panel, request).await?;
            let table = tokens_table(panel, &user).load::<AccessToken>(request).await?;
            let form = token_form(panel).resolve().await?;
            let props = json!({
                "title": "Access tokens",
                "breadcrumbs": panel.breadcrumbs(Vec::new(), "Access tokens"),
                "table": table,
                "form": form,
                "values": {},
                "action": { "url": tokens_url(panel), "method": "post" },
            });
            render(panel, request, "admin/AccessTokens", props).await
        })
    }
}

impl ErasedPage for ActivityPage {
    fn slug(&self) -> String {
        ACTIVITY_SLUG.into()
    }

    fn nav(&self) -> NavMeta {
        nav(ACTIVITY_SLUG, "Activity", "clock")
    }

    fn visible<'a>(&'a self, _: &'a Request) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async { Ok(true) })
    }

    fn badge<'a>(&'a self, _: &'a Request) -> BoxFuture<'a, laravel::Result<Option<String>>> {
        Box::pin(async { Ok(None) })
    }

    fn show<'a>(&'a self, panel: &'a Panel, request: &'a Arc<Request>) -> BoxFuture<'a, laravel::Result<Page>> {
        Box::pin(async move {
            let user = panel.current_user(request).await?.ok_or_else(|| laravel::abort(403))?;
            let id = user.id.clone().ok_or_else(|| laravel::abort(403))?;
            let mut table = activity_table(panel).await?;
            if !panel.sees_all_activity(&user, request).await? {
                table = table.where_eq("actor_id", id);
            }
            table = table.where_eq("panel", panel.panel_id());
            if let Some(tenant) = crate::tenancy::active_key() {
                table = table.where_eq("tenant", tenant);
            }
            let table = table.load::<ActivityEntry>(request).await?;
            let props = json!({
                "title": "Activity",
                "breadcrumbs": panel.breadcrumbs(Vec::new(), "Activity"),
                "table": table,
            });
            render(panel, request, "admin/Activity", props).await
        })
    }
}

pub(crate) async fn create_token(panel: &Panel, request: Request) -> laravel::Result<Redirect> {
    let request = Arc::new(request);
    let (user, id) = token_user(panel, &request).await?;
    let values = token_form(panel).validate(&request).await?;
    let name = values.get("name").and_then(Value::as_str).unwrap_or_default();
    let mut token = AccessToken::issue(&id, name)
        .panel(panel.panel_id())
        .resources(slugs(values.get("resources")));
    if values.get("read_only").and_then(Value::as_bool).unwrap_or(false) {
        token = token.read_only();
    }
    token = expiry(token, values.get("expires_at"));
    let issued = token.create().await?;
    let reveal = laravel::str::random(40);
    cache::put(
        &reveal_key(panel, &reveal),
        Held {
            user: id,
            token: issued.plain_text,
        },
        REVEAL_FOR.minutes(),
    )
    .await?;
    inertia::flash(
        "accessToken",
        json!({
            "id": issued.token.id,
            "name": issued.token.name,
            "revealUrl": format!("{}/reveal/{reveal}", tokens_url(panel)),
        }),
    )?;
    Notification::make().title("Access token created.").success().send()?;
    log(
        panel,
        &user,
        Some(issued.token.id.to_string()),
        "create",
        json!({
            "name": issued.token.name,
            "prefix": issued.token.prefix,
            "read_only": issued.token.read_only,
            "resources": issued.token.resources,
            "expires_at": issued.token.expires_at,
        }),
    )
    .await?;
    Ok(Redirect::to(tokens_url(panel)))
}

pub(crate) async fn reveal_token(panel: &Panel, id: &str, request: Request) -> laravel::Result<Json<Value>> {
    let request = Arc::new(request);
    let (_, user) = token_user(panel, &request).await?;
    let held: Option<Held> = cache::pull(&reveal_key(panel, id)).await?;
    match held {
        Some(held) if held.user == user => Ok(Json(json!({ "token": held.token }))),
        _ => Err(laravel::abort(404)),
    }
}

pub(crate) async fn run_token_action(panel: &Panel, name: &str, request: Request) -> laravel::Result<Redirect> {
    let request = Arc::new(request);
    let (user, id) = token_user(panel, &request).await?;
    let redirect = tokens_table(panel, &id)
        .run_action::<AccessToken>(name, &request)
        .await?;
    if name == "delete" {
        let (_, key, payload) = crate::access::activity::action_entry(name, request.parse()?);
        log(panel, &user, key, "revoke", payload).await?;
    }
    Ok(redirect)
}

async fn log(
    panel: &Panel,
    user: &AdminUser,
    key: Option<String>,
    operation: &str,
    payload: Value,
) -> laravel::Result<()> {
    if !panel.has_activity_log() {
        return Ok(());
    }
    let mut activity = NewActivity::ui(TOKENS_SLUG, operation)
        .actor_name(&user.name)
        .payload(payload);
    if let Some(id) = &user.id {
        activity = activity.actor(id);
    }
    if let Some(key) = key {
        activity = activity.key(key);
    }
    activity.record().await.map(drop)
}

fn reveal_key(panel: &Panel, id: &str) -> String {
    format!("laravel_admin.reveal.{}.{id}", panel.panel_id())
}

#[derive(Serialize, Deserialize)]
struct Held {
    user: String,
    token: String,
}

fn nav(slug: &str, label: &str, icon: &str) -> NavMeta {
    NavMeta {
        slug: slug.into(),
        label: label.into(),
        group: Some(GROUP.into()),
        icon: Some(icon.into()),
        sort: 900,
        parent: None,
    }
}

fn tokens_url(panel: &Panel) -> String {
    format!("{}/{TOKENS_SLUG}", panel.prefix())
}

async fn token_user(panel: &Panel, request: &Arc<Request>) -> laravel::Result<(AdminUser, String)> {
    let user = panel.current_user(request).await?.ok_or_else(|| laravel::abort(403))?;
    let id = user.id.clone().ok_or_else(|| laravel::abort(403))?;
    allow(panel.may_use_tokens(&user, request).await?)?;
    Ok((user, id))
}

fn expiry(token: NewAccessToken, value: Option<&Value>) -> NewAccessToken {
    match value
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .and_then(|value| value.parse::<Timestamp>().ok())
    {
        Some(expires_at) => token.expires_at(expires_at),
        None => token,
    }
}

fn slugs(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(slugs)) => slugs
            .iter()
            .filter_map(|slug| slug.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn resource_options(panel: &Panel) -> Vec<(String, String)> {
    panel
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            Entry::Resource(resource) => Some((resource.slug(), resource.plural_label())),
            Entry::Page(_) => None,
        })
        .collect()
}

fn token_form(panel: &Panel) -> Form {
    Form::make()
        .field(
            TextInput::make("name")
                .label("Name")
                .placeholder("Claude")
                .helper_text("What the token is for, so you can tell it apart later.")
                .required(),
        )
        .field(
            Toggle::make("read_only")
                .label("Read-only")
                .helper_text("The token can read data but not change it."),
        )
        .field(
            CheckboxList::make("resources")
                .label("Limit to resources")
                .helper_text("Leave all unchecked to reach every resource.")
                .options(resource_options(panel))
                .columns(2),
        )
        .field(
            DateTimePicker::make("expires_at")
                .label("Expires")
                .helper_text("Leave empty for a token that never expires."),
        )
}

fn tokens_table(panel: &Panel, user: &str) -> Table {
    Table::make()
        .column(TextColumn::make("name").label("Name"))
        .column(TextColumn::make("prefix").label("Token"))
        .column(BooleanColumn::make("read_only").label("Read-only"))
        .column(BadgesColumn::make("resources").label("Limited to"))
        .column(DateColumn::make("last_used_at").label("Last used").since())
        .column(DateColumn::make("expires_at").label("Expires").date_time())
        .column(DateColumn::make("created_at").label("Created").since())
        .where_eq("user_id", user)
        .where_eq("panel", panel.panel_id())
        .default_sort("id", Direction::Desc)
        .actions([DeleteAction::make()
            .label("Revoke")
            .modal_heading("Revoke this token?")
            .modal_description("Anything that uses it stops working right away.")
            .confirm_label("Revoke")
            .success_message("Access token revoked.")])
        .bulk_actions(Vec::<Action>::new())
        .header_actions(Vec::<Action>::new())
        .actions_url(format!("{}/actions", tokens_url(panel)))
        .record_labels("token", "tokens")
}

async fn activity_table(panel: &Panel) -> laravel::Result<Table> {
    let mut operations: Vec<String> = OPERATIONS.iter().map(|operation| (*operation).to_owned()).collect();
    let mut used = ActivityEntry::query()
        .distinct()
        .filter(ActivityEntry::panel.eq(panel.panel_id()));
    if let Some(tenant) = crate::tenancy::active_key() {
        used = used.filter(ActivityEntry::tenant.eq(tenant));
    }
    let used: Vec<String> = used.pluck(ActivityEntry::operation).await?;
    for operation in used {
        if !operations.contains(&operation) {
            operations.push(operation);
        }
    }
    Ok(Table::make()
        .column(DateColumn::make("created_at").label("When").date_time().sortable())
        .column(TextColumn::make("actor_name").label("Actor").searchable())
        .column(
            BadgeColumn::make("source")
                .label("Source")
                .colors([("ui", "gray"), ("mcp", "blue"), ("ai", "green")]),
        )
        .column(TextColumn::make("resource").label("Resource").searchable())
        .column(TextColumn::make("record_key").label("Record").searchable())
        .column(TextColumn::make("operation").label("Operation"))
        .column(TextColumn::make("token_name").label("Token"))
        .column(Column::new("json", "payload").label("Payload"))
        .filter(
            SelectFilter::make("resource")
                .label("Resource")
                .options(resource_options(panel)),
        )
        .filter(
            SelectFilter::make("operation")
                .label("Operation")
                .options(operations.into_iter().map(|operation| (operation.clone(), operation))),
        )
        .filter(SelectFilter::make("source").label("Source").options([
            ("ui", "Panel"),
            ("mcp", "MCP"),
            ("ai", "Assistant"),
        ]))
        .default_sort("id", Direction::Desc)
        .per_page(25)
        .actions(Vec::<Action>::new())
        .bulk_actions(Vec::<Action>::new())
        .header_actions(Vec::<Action>::new())
        .record_labels("entry", "entries"))
}
