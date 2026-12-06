use std::collections::VecDeque;

use futures_util::stream;
use laravel::http::client::{self, PendingRequest, ServerSentEvent};
use laravel::stream::{BoxStream, Stream, StreamExt};
use serde_json::Value;

use super::message::{Call, Message};
use super::{AiProvider, ResolvedModel};

pub(crate) struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

pub(crate) struct Prompt<'a> {
    pub system: &'a str,
    pub tools: &'a [ToolDefinition],
    pub messages: &'a [Message],
}

#[derive(Debug, Clone)]
pub(crate) struct Failure {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl Failure {
    pub(super) fn unavailable(message: impl Into<String>) -> Self {
        Self {
            status: 502,
            code: "provider_unavailable",
            message: message.into(),
        }
    }

    pub(super) fn interrupted() -> Self {
        Self::unavailable("The connection to the AI provider was interrupted.")
    }
}

pub(crate) enum Delta {
    Text(String),
    Call(Call),
    Finished(Reply),
    Failed(Failure),
}

pub(crate) struct Reply {
    pub stop: Stop,
    pub message: Message,
    pub usage: Usage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    End,
    Tools,
    MaxTokens,
    Refusal,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Usage {
    pub input: u64,
    pub output: u64,
}

pub(crate) struct Completion {
    deltas: BoxStream<'static, Delta>,
}

impl Completion {
    pub(crate) fn deltas(self) -> BoxStream<'static, Delta> {
        self.deltas
    }
}

pub(crate) async fn open(resolved: &ResolvedModel, prompt: Prompt<'_>) -> Result<Completion, Failure> {
    let deltas = match resolved.provider {
        AiProvider::Anthropic => anthropic_deltas(resolved, &prompt).await?,
        _ => openai_deltas(resolved, &prompt).await?,
    };
    Ok(Completion { deltas })
}

async fn anthropic_deltas(resolved: &ResolvedModel, prompt: &Prompt<'_>) -> Result<BoxStream<'static, Delta>, Failure> {
    let response = send(super::anthropic::request(resolved, prompt), &resolved.model).await?;
    Ok(super::anthropic::deltas(response.events()))
}

async fn openai_deltas(resolved: &ResolvedModel, prompt: &Prompt<'_>) -> Result<BoxStream<'static, Delta>, Failure> {
    let response = send(super::openai::request(resolved, prompt), &resolved.model).await?;
    Ok(super::openai::deltas(response.events(), resolved.provider.id()))
}

async fn send(request: PendingRequest, model: &str) -> Result<client::StreamedResponse, Failure> {
    let response = match request.stream().await {
        Ok(response) => response,
        Err(error) => {
            tracing::warn!(%error, "the AI provider could not be reached");
            return Err(Failure::unavailable("The AI provider could not be reached."));
        }
    };
    if response.successful() {
        return Ok(response);
    }
    let status = response.status().as_u16();
    let body = response.into_response().await.ok();
    let detail = body
        .as_ref()
        .and_then(|body| body.json::<Value>().ok())
        .and_then(|json| json["error"]["message"].as_str().map(str::to_owned));
    tracing::warn!(status, detail = detail.as_deref(), "the AI provider rejected a request");
    Err(rejection(status, model, detail))
}

fn rejection(status: u16, model: &str, detail: Option<String>) -> Failure {
    let (status, code, message) = match status {
        401 | 403 => (502, "provider_auth", "The AI provider rejected the API key.".to_owned()),
        404 => (
            502,
            "provider_model",
            format!("The AI provider does not know the model `{model}`. Check the model id in the AI configuration."),
        ),
        429 => (
            429,
            "provider_rate_limited",
            "The AI provider is rate limiting requests. Try again shortly.".to_owned(),
        ),
        400 | 422 => (
            502,
            "provider_rejected",
            match detail {
                Some(detail) => format!("The AI provider rejected the request: {detail}"),
                None => "The AI provider rejected the request.".to_owned(),
            },
        ),
        _ => (
            502,
            "provider_unavailable",
            "The AI provider is unavailable.".to_owned(),
        ),
    };
    Failure { status, code, message }
}

pub(super) fn drive<S>(
    events: impl Stream<Item = Result<ServerSentEvent, client::Error>> + Send + Unpin + 'static,
    turn: S,
    handle: fn(&mut S, &ServerSentEvent, &mut VecDeque<Delta>) -> bool,
    end: fn(&mut S, &mut VecDeque<Delta>),
) -> BoxStream<'static, Delta>
where
    S: Send + 'static,
{
    stream::unfold(
        (events, turn, VecDeque::new(), false),
        move |(mut events, mut turn, mut queue, mut done)| async move {
            loop {
                if let Some(delta) = queue.pop_front() {
                    return Some((delta, (events, turn, queue, done)));
                }
                if done {
                    return None;
                }
                match events.next().await {
                    Some(Ok(event)) => done = handle(&mut turn, &event, &mut queue),
                    Some(Err(error)) => {
                        tracing::warn!(%error, "the AI provider stream broke");
                        queue.push_back(Delta::Failed(Failure::interrupted()));
                        done = true;
                    }
                    None => {
                        end(&mut turn, &mut queue);
                        done = true;
                    }
                }
            }
        },
    )
    .boxed()
}

pub(super) fn append(object: &mut Value, key: &str, text: &str) {
    match object.get_mut(key) {
        Some(Value::String(existing)) => existing.push_str(text),
        _ => object[key] = Value::String(text.to_owned()),
    }
}

pub(super) fn parse_arguments(arguments: &str) -> Option<serde_json::Map<String, Value>> {
    if arguments.trim().is_empty() {
        return Some(serde_json::Map::new());
    }
    match serde_json::from_str(arguments) {
        Ok(Value::Object(input)) => Some(input),
        _ => None,
    }
}
