use std::collections::HashMap;
use std::sync::Arc;

use laravel::axum::body::{Body, to_bytes};
use laravel::axum::extract::Request;
use laravel::http::sse::{Event, EventStream};
use laravel::http::{IntoResponse, Json, Response};
use laravel::rate_limit::{self, Limit};
use laravel::stream::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};

use super::access::{Access, Halt, Refusal, authorize, settle};
use super::conversation::{Chat, Shown, Status};
use super::prompt::{self, Context};
use super::tools::Toolbox;
use super::{Call, Completion, Delta, Failure, Message, Params, Prompt, ResolvedModel, Stop, ToolResult, open};
use crate::panel::Panel;

const MAX_BODY: usize = 256 * 1024;
const MAX_MESSAGE: usize = 20_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Payload {
    conversation: Option<String>,
    message: Option<String>,
    context: Option<Context>,
    model: Option<String>,
    #[serde(default)]
    decisions: HashMap<String, Decision>,
    #[serde(default)]
    resume: bool,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Decision {
    Approve,
    Reject,
}

fn invalid(message: &str) -> Halt {
    Refusal::new(422, "invalid", message).into()
}

async fn read(body: Body) -> Result<Payload, Halt> {
    let bytes = to_bytes(body, MAX_BODY)
        .await
        .map_err(|_| invalid("The request body is too large or unreadable."))?;
    let mut body: Payload = serde_json::from_slice(&bytes).map_err(|_| invalid("The request body is not valid."))?;
    if let Some(message) = &mut body.message {
        *message = message.trim().to_owned();
        if message.is_empty() || message.chars().count() > MAX_MESSAGE {
            return Err(invalid("The message must be between 1 and 20000 characters."));
        }
    }
    if body.conversation.is_none() && body.message.is_none() {
        return Err(invalid("A new conversation needs a message."));
    }
    Ok(body)
}

fn failure(failure: Failure) -> Halt {
    Refusal::new(failure.status, failure.code, failure.message).into()
}

async fn throttle(access: &Access, per_minute: u32) -> Result<(), Halt> {
    let key = format!("admin-ai:{}:{}", access.owner.panel, access.owner.user_id);
    match rate_limit::attempt(&key, Limit::per_minute(per_minute)).await? {
        Ok(_) => Ok(()),
        Err(_) => Err(Refusal::new(
            429,
            "rate_limited",
            "You are sending messages too quickly. Try again shortly.",
        )
        .into()),
    }
}

fn event(name: &str, data: Value) -> Event {
    Event::new(name, Json(data))
}

pub(crate) async fn chat(panel: Arc<Panel>, params: Params, request: Request) -> laravel::Result<Response> {
    settle(async {
        let (parts, body) = request.into_parts();
        let access = authorize(&panel, parts, params.tenant).await?;
        let body = read(body).await?;
        let resolved = panel
            .ai
            .resolve()
            .map_err(|_| Refusal::new(503, "unavailable", "The AI assistant is not available."))?;
        if body.message.is_some() {
            throttle(&access, panel.ai.rate_limit()).await?;
        }
        let resolved = resolved.pick(body.model.as_deref());
        let (provider, model) = (resolved.provider.id(), resolved.model.as_str());
        let chat = match &body.conversation {
            Some(id) => Chat::find(access.owner.clone(), id, provider, model)
                .await?
                .ok_or_else(|| Refusal::new(404, "not_found", "That conversation does not exist."))?,
            None => Chat::begin(access.owner.clone(), provider, model),
        };
        let exchange = Exchange {
            panel: &panel,
            access: &access,
            resolved,
            body: &body,
        };
        exchange.run(chat).await
    })
    .await
}

struct Exchange<'a> {
    panel: &'a Arc<Panel>,
    access: &'a Access,
    resolved: &'a ResolvedModel,
    body: &'a Payload,
}

enum Finish {
    Stop(&'static str),
    Model(Completion),
}

impl Exchange<'_> {
    async fn run(&self, mut chat: Chat) -> Result<Response, Halt> {
        let toolbox = &self.access.toolbox;
        let Some(plan) = self.plan(&chat) else {
            return Ok(stream(chat, toolbox, Vec::new(), Finish::Stop("approval")));
        };
        let shown = self.execute(&mut chat, plan).await;
        if !shown.is_empty() {
            chat.save().await?;
        }
        if let Some(text) = &self.body.message {
            let context = self.body.context.as_ref().and_then(Context::render);
            chat.push_user(text.clone(), context);
        }
        if self.body.resume {
            chat.resume();
        }
        if chat.steps() >= self.panel.ai.max_steps() {
            chat.save().await?;
            return Ok(stream(chat, toolbox, shown, Finish::Stop("limit")));
        }
        if chat.is_settled() {
            chat.save().await?;
            return Ok(stream(chat, toolbox, shown, Finish::Stop("end")));
        }
        let system = prompt::system(self.panel);
        let tools = toolbox.definitions();
        let messages = chat.messages();
        let completion = open(
            self.resolved,
            Prompt {
                system: &system,
                tools: &tools,
                messages: &messages,
            },
        )
        .await
        .map_err(failure)?;
        chat.save().await?;
        Ok(stream(chat, toolbox, shown, Finish::Model(completion)))
    }

    fn plan(&self, chat: &Chat) -> Option<Vec<(Call, bool)>> {
        let mut plan = Vec::new();
        for call in chat.pending() {
            let run = if self.body.message.is_some() {
                false
            } else if !self.access.toolbox.review(&call).needs_approval {
                true
            } else {
                match self.body.decisions.get(&call.id)? {
                    Decision::Approve => true,
                    Decision::Reject => false,
                }
            };
            plan.push((call, run));
        }
        Some(plan)
    }

    async fn execute(&self, chat: &mut Chat, plan: Vec<(Call, bool)>) -> Vec<Shown> {
        let moved_on = self.body.message.is_some();
        let mut results: Vec<ToolResult> = Vec::new();
        let mut shown = Vec::new();
        for (call, run) in plan {
            let (result, display) = if run {
                self.access.toolbox.run(self.access.maker.fork(), &call).await
            } else {
                Toolbox::decline(&call, moved_on)
            };
            results.push(result);
            shown.push(display);
        }
        if !results.is_empty() {
            chat.push_results(results, shown.clone());
        }
        shown
    }
}

fn tool_event(shown: &Shown) -> Event {
    let status = match shown.status {
        Status::Done => "done",
        Status::Error => "error",
        Status::Declined => "declined",
    };
    event(
        "tool",
        json!({
            "id": shown.id,
            "status": status,
            "summary": shown.summary,
            "preview": shown.preview,
            "view": shown.view,
            "wrote": shown.wrote,
        }),
    )
}

fn stream(mut chat: Chat, toolbox: &Toolbox, shown: Vec<Shown>, finish: Finish) -> Response {
    let start = event(
        "start",
        json!({ "conversation": { "id": chat.id.to_string(), "title": chat.title } }),
    );
    let toolbox = toolbox.clone();
    EventStream::channel(async move |sender| {
        sender.send(start).await?;
        for shown in &shown {
            sender.send(tool_event(shown)).await?;
        }
        match finish {
            Finish::Stop(stop) => sender.send(event("done", json!({ "stop": stop }))).await,
            Finish::Model(completion) => {
                let mut deltas = completion.deltas();
                while let Some(delta) = deltas.next().await {
                    match delta {
                        Delta::Text(delta) => sender.send(event("text", json!({ "delta": delta }))).await?,
                        Delta::Call(call) => sender.send(event("call", toolbox.event(&call))).await?,
                        Delta::Failed(failure) => {
                            let error = json!({ "message": failure.message, "code": failure.code });
                            return sender.send(event("error", error)).await;
                        }
                        Delta::Finished(reply) => {
                            tracing::debug!(
                                input = reply.usage.input,
                                output = reply.usage.output,
                                "the AI reply finished"
                            );
                            let stop = stop_of(&toolbox, reply.stop, &reply.message);
                            chat.push_assistant(reply.message);
                            chat.save().await?;
                            return sender.send(event("done", json!({ "stop": stop }))).await;
                        }
                    }
                }
                let error =
                    json!({ "message": "The AI provider ended the reply early.", "code": "provider_unavailable" });
                sender.send(event("error", error)).await
            }
        }
    })
    .without_end_event()
    .into_response()
}

fn stop_of(toolbox: &Toolbox, stop: Stop, message: &Message) -> &'static str {
    let calls: &[Call] = match message {
        Message::Assistant { calls, .. } => calls,
        _ => &[],
    };
    if calls.iter().any(|call| toolbox.review(call).needs_approval) {
        return "approval";
    }
    if !calls.is_empty() {
        return "tools";
    }
    match stop {
        Stop::End | Stop::Tools => "end",
        Stop::MaxTokens => "max_tokens",
        Stop::Refusal => "refusal",
    }
}
