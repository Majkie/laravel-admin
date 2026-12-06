use std::collections::HashMap;

use laravel::db::Condition;
use laravel::model::{create, model};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::tools::Toolbox;
use super::{Call, Message, ToolResult};

const TITLE_LENGTH: usize = 60;
const LISTED: u64 = 30;

#[model(table = "admin_ai_conversations")]
pub(crate) struct Conversation {
    pub id: Uuid,
    pub panel: String,
    pub user_id: String,
    pub tenant: Option<String>,
    pub title: String,
    pub messages: Value,
    pub provider: String,
    pub model: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone)]
pub(crate) struct Owner {
    pub panel: String,
    pub user_id: String,
    pub tenant: Option<String>,
}

impl Owner {
    fn condition(&self) -> Condition {
        let tenant = match &self.tenant {
            Some(tenant) => Conversation::tenant.eq(tenant),
            None => Conversation::tenant.is_null(),
        };
        Conversation::panel.eq(&self.panel) & Conversation::user_id.eq(&self.user_id) & tenant
    }

    pub(crate) async fn recent(&self) -> laravel::Result<Vec<Value>> {
        let conversations = Conversation::query()
            .filter(self.condition())
            .order_by(Conversation::updated_at.desc())
            .limit(LISTED)
            .get()
            .await?;
        Ok(conversations
            .into_iter()
            .map(|conversation| {
                json!({
                    "id": conversation.id.to_string(),
                    "title": conversation.title,
                    "updatedAt": conversation.updated_at.to_string(),
                })
            })
            .collect())
    }

    pub(crate) async fn forget(&self, id: &str) -> laravel::Result<bool> {
        let Ok(id) = id.parse::<Uuid>() else {
            return Ok(false);
        };
        let deleted = Conversation::query()
            .filter(self.condition() & Conversation::id.eq(id))
            .delete()
            .await?;
        Ok(deleted > 0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Done,
    Error,
    Declined,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shown {
    pub id: String,
    pub status: Status,
    pub summary: Option<String>,
    pub preview: Option<String>,
    pub view: Option<Value>,
    pub wrote: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Turn {
    pub message: Message,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown: Vec<Shown>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resumed: bool,
}

impl Turn {
    fn of(message: Message) -> Self {
        Self {
            message,
            shown: Vec::new(),
            resumed: false,
        }
    }
}

pub(crate) struct Chat {
    pub id: Uuid,
    pub title: String,
    owner: Owner,
    provider: String,
    model: String,
    turns: Vec<Turn>,
    stored: bool,
}

impl Chat {
    pub(crate) fn begin(owner: Owner, provider: &str, model: &str) -> Self {
        Self {
            id: uuid7(),
            title: String::new(),
            owner,
            provider: provider.to_owned(),
            model: model.to_owned(),
            turns: Vec::new(),
            stored: false,
        }
    }

    pub(crate) async fn find(owner: Owner, id: &str, provider: &str, model: &str) -> laravel::Result<Option<Self>> {
        let Ok(id) = id.parse::<Uuid>() else {
            return Ok(None);
        };
        let Some(conversation) = Conversation::query()
            .filter(owner.condition() & Conversation::id.eq(id))
            .first()
            .await?
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            id,
            title: conversation.title,
            owner,
            provider: provider.to_owned(),
            model: model.to_owned(),
            turns: serde_json::from_value(conversation.messages)?,
            stored: true,
        }))
    }

    pub(crate) async fn save(&mut self) -> laravel::Result<()> {
        let messages = serde_json::to_value(&self.turns)?;
        if self.stored {
            Conversation::query()
                .filter(self.owner.condition() & Conversation::id.eq(self.id))
                .update()
                .title(&self.title)
                .messages(messages)
                .provider(&self.provider)
                .model(&self.model)
                .await?;
        } else {
            create!(Conversation {
                id: self.id,
                panel: self.owner.panel.clone(),
                user_id: self.owner.user_id.clone(),
                tenant: self.owner.tenant.clone(),
                title: self.title.clone(),
                messages,
                provider: self.provider.clone(),
                model: self.model.clone()
            })
            .await?;
            self.stored = true;
        }
        Ok(())
    }

    pub(crate) fn messages(&self) -> Vec<Message> {
        self.turns.iter().map(|turn| turn.message.clone()).collect()
    }

    pub(crate) fn push_user(&mut self, text: String, context: Option<String>) {
        if self.title.is_empty() {
            self.title = title_of(&text);
        }
        self.turns.push(Turn::of(Message::User { text, context }));
    }

    pub(crate) fn push_assistant(&mut self, message: Message) {
        self.turns.push(Turn::of(message));
    }

    pub(crate) fn push_results(&mut self, results: Vec<ToolResult>, shown: Vec<Shown>) {
        self.turns.push(Turn {
            message: Message::Tool { results },
            shown,
            resumed: false,
        });
    }

    pub(crate) fn resume(&mut self) {
        if let Some(turn) = self.turns.last_mut() {
            turn.resumed = true;
        }
    }

    pub(crate) fn pending(&self) -> Vec<Call> {
        let Some(at) = self
            .turns
            .iter()
            .rposition(|turn| matches!(turn.message, Message::Assistant { .. }))
        else {
            return Vec::new();
        };
        let Message::Assistant { calls, .. } = &self.turns[at].message else {
            return Vec::new();
        };
        let answered: Vec<&str> = self.turns[at + 1..]
            .iter()
            .filter_map(|turn| match &turn.message {
                Message::Tool { results } => Some(results),
                _ => None,
            })
            .flatten()
            .map(|result| result.id.as_str())
            .collect();
        calls
            .iter()
            .filter(|call| !answered.contains(&call.id.as_str()))
            .cloned()
            .collect()
    }

    pub(crate) fn steps(&self) -> usize {
        let mut steps = 0;
        for turn in self.turns.iter().rev() {
            if turn.resumed {
                break;
            }
            match &turn.message {
                Message::User { .. } => break,
                Message::Assistant { .. } => steps += 1,
                Message::Tool { .. } => {}
            }
        }
        steps
    }

    pub(crate) fn is_settled(&self) -> bool {
        matches!(
            self.turns.last().map(|turn| &turn.message),
            Some(Message::Assistant { calls, .. }) if calls.is_empty()
        )
    }

    pub(crate) fn stop(&self, toolbox: &Toolbox) -> &'static str {
        let pending = self.pending();
        if pending.iter().any(|call| toolbox.review(call).needs_approval) {
            "approval"
        } else if !pending.is_empty() || !self.is_settled() {
            "tools"
        } else {
            "end"
        }
    }

    pub(crate) fn view(&self, toolbox: &Toolbox) -> Value {
        let shown: HashMap<&str, &Shown> = self
            .turns
            .iter()
            .flat_map(|turn| &turn.shown)
            .map(|shown| (shown.id.as_str(), shown))
            .collect();
        let messages: Vec<Value> = self
            .turns
            .iter()
            .filter_map(|turn| match &turn.message {
                Message::User { text, .. } => Some(json!({ "role": "user", "text": text })),
                Message::Assistant { text, calls, .. } => Some(json!({
                    "role": "assistant",
                    "text": text,
                    "calls": calls.iter().map(|call| toolbox.describe(call, shown.get(call.id.as_str()).copied())).collect::<Vec<_>>(),
                })),
                Message::Tool { .. } => None,
            })
            .collect();
        json!({
            "id": self.id.to_string(),
            "title": self.title,
            "messages": messages,
            "stop": self.stop(toolbox),
        })
    }
}

fn title_of(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= TITLE_LENGTH {
        return collapsed;
    }
    let mut title: String = collapsed.chars().take(TITLE_LENGTH).collect();
    title.push('…');
    title
}
