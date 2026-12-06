use std::sync::Arc;

use serde_json::{Value, json};

use super::conversation::{Shown, Status};
use super::edits::{self, SUGGEST_EDITS};
use super::records::{self, SHOW_RECORDS};
use super::widgets::{self, SHOW_WIDGET};
use super::{Call, Confirm, ToolDefinition, ToolResult};
use crate::mcp::{Assistant, Effect, Grant, Maker, Outcome, effect, invoke, offered_tools, subject};
use crate::panel::{Entry, Panel};

const PREVIEW_LENGTH: usize = 2000;

#[derive(Clone)]
pub(crate) struct Toolbox {
    panel: Arc<Panel>,
    grant: Grant,
}

pub(crate) struct Review {
    pub effect: Effect,
    pub subject: Option<String>,
    pub needs_approval: bool,
}

impl Review {
    fn effect_name(&self) -> &'static str {
        match self.effect {
            Effect::Read => "read",
            Effect::Write => "write",
            Effect::Destructive => "destructive",
        }
    }
}

impl Toolbox {
    pub(crate) fn new(panel: &Arc<Panel>, user_id: String) -> Self {
        let grant = Grant::Assistant(Assistant {
            user_id: Some(user_id),
            panel: panel.panel_id().to_owned(),
            read_only: panel.ai.is_read_only(),
        });
        Self {
            panel: Arc::clone(panel),
            grant,
        }
    }

    pub(crate) fn grant(&self) -> &Grant {
        &self.grant
    }

    pub(crate) fn definitions(&self) -> Vec<ToolDefinition> {
        let offered = offered_tools(&self.panel, &self.grant, false);
        let listing = offered
            .iter()
            .find(|tool| tool.name == "list_records")
            .map(|tool| &tool.schema);
        let show = listing.map(records::definition);
        let suggest = offered
            .iter()
            .find(|tool| tool.name == "describe_resource")
            .map(|tool| edits::definition(&tool.schema));
        let widget = self.panel.has_dashboard_widgets().then(widgets::definition);
        offered
            .iter()
            .map(|tool| ToolDefinition {
                name: tool.name.clone(),
                description: tool.description.clone(),
                schema: tool.schema.clone(),
            })
            .chain(show)
            .chain(suggest)
            .chain(widget)
            .collect()
    }

    pub(crate) fn review(&self, call: &Call) -> Review {
        let effect = if is_view(&call.name) {
            Effect::Read
        } else {
            effect(&self.panel, &self.grant, &call.name, &call.input)
        };
        let needs_approval = match (effect, self.panel.ai.confirm()) {
            (Effect::Read, _) => false,
            (Effect::Write, Confirm::Writes) | (Effect::Destructive, _) => true,
            (Effect::Write, Confirm::Destructive) => false,
        };
        Review {
            effect,
            subject: self.subject(call),
            needs_approval,
        }
    }

    fn subject(&self, call: &Call) -> Option<String> {
        if call.name == SHOW_WIDGET {
            return None;
        }
        if !is_view(&call.name) {
            return subject(&self.panel, &self.grant, &call.name, &call.input);
        }
        let slug = call.input.get("resource")?.as_str()?;
        match self.panel.entry(slug)? {
            Entry::Resource(resource) => Some(resource.plural_label()),
            Entry::Page(_) => None,
        }
    }

    pub(crate) fn event(&self, call: &Call) -> Value {
        let review = self.review(call);
        json!({
            "id": call.id,
            "name": call.name,
            "input": call.input,
            "subject": review.subject,
            "effect": review.effect_name(),
            "needsApproval": review.needs_approval,
        })
    }

    pub(crate) fn describe(&self, call: &Call, shown: Option<&Shown>) -> Value {
        let mut described = self.event(call);
        described["status"] = match shown {
            Some(shown) => json!(shown.status),
            None => json!("pending"),
        };
        described["summary"] = json!(shown.and_then(|shown| shown.summary.as_deref()));
        described["preview"] = json!(shown.and_then(|shown| shown.preview.as_deref()));
        described["view"] = json!(shown.and_then(|shown| shown.view.as_ref()));
        described
    }

    pub(crate) async fn run(&self, maker: Maker, call: &Call) -> (ToolResult, Shown) {
        let wrote = self.review(call).effect != Effect::Read;
        let mut input = call.input.clone();
        input.remove("tenant");
        let (outcome, view) = match call.name.as_str() {
            SHOW_RECORDS => records::show(&self.panel, &self.grant, maker, input).await,
            SUGGEST_EDITS => edits::suggest(&self.panel, &self.grant, maker, input).await,
            SHOW_WIDGET => widgets::show(&self.panel, maker, input).await,
            _ => (invoke(&self.panel, &self.grant, maker, &call.name, input).await, None),
        };
        let status = if outcome.is_error { Status::Error } else { Status::Done };
        let shown = Shown {
            id: call.id.clone(),
            status,
            summary: Some(summary(&call.name, &outcome)),
            preview: Some(preview(&outcome.value)),
            view,
            wrote: wrote && !outcome.is_error,
        };
        let result = ToolResult {
            id: call.id.clone(),
            name: call.name.clone(),
            output: outcome.value,
            error: outcome.is_error,
        };
        (result, shown)
    }

    pub(crate) fn decline(call: &Call, moved_on: bool) -> (ToolResult, Shown) {
        let message = if moved_on {
            "The user moved on without answering, so this was not run."
        } else {
            "The user declined this action, so it was not run."
        };
        let result = ToolResult {
            id: call.id.clone(),
            name: call.name.clone(),
            output: json!({ "error": "declined", "message": message }),
            error: true,
        };
        let shown = Shown {
            id: call.id.clone(),
            status: Status::Declined,
            summary: None,
            preview: None,
            view: None,
            wrote: false,
        };
        (result, shown)
    }
}

fn is_view(name: &str) -> bool {
    matches!(name, SHOW_RECORDS | SUGGEST_EDITS | SHOW_WIDGET)
}

fn preview(value: &Value) -> String {
    let pretty = serde_json::to_string_pretty(value).unwrap_or_default();
    pretty.chars().take(PREVIEW_LENGTH).collect()
}

fn summary(name: &str, outcome: &Outcome) -> String {
    let value = &outcome.value;
    if outcome.is_error {
        return value["message"].as_str().unwrap_or("Failed").to_owned();
    }
    let count = |key: &str, noun: &str| {
        let count = value[key].as_array().map_or(0, Vec::len);
        format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
    };
    match name {
        "list_resources" => count("resources", "resource"),
        "list_records" => match value["pagination"]["total"].as_u64() {
            Some(total) => format!("{total} record{}", if total == 1 { "" } else { "s" }),
            None => count("rows", "record"),
        },
        "get_record" => value["title"].as_str().unwrap_or("Record loaded").to_owned(),
        SHOW_RECORDS | SHOW_WIDGET => "Shown".to_owned(),
        SUGGEST_EDITS => "Suggested".to_owned(),
        _ if value["created"] == true => "Created".to_owned(),
        _ if value["updated"] == true => "Updated".to_owned(),
        _ if value["deleted"] == true => "Deleted".to_owned(),
        _ => value["messages"]
            .as_array()
            .and_then(|messages| messages.first())
            .and_then(Value::as_str)
            .unwrap_or("Done")
            .to_owned(),
    }
}
