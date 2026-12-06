use std::collections::{BTreeMap, VecDeque};

use laravel::http::client::{self, PendingRequest, ServerSentEvent};
use laravel::stream::{BoxStream, Stream};
use serde_json::{Value, json};

use super::ResolvedModel;
use super::message::{Call, Message, wire_text};
use super::provider::{Delta, Failure, Prompt, Reply, Stop, Usage, append, drive, parse_arguments};

const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";
const FALLBACK_MODELS: [&str; 5] = [
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-5",
    "claude-fable-5-2",
    "claude-fable-5-1",
];

pub(super) fn request(resolved: &ResolvedModel, prompt: &Prompt<'_>) -> PendingRequest {
    let fallback = resolved.base_url == DEFAULT_BASE_URL && FALLBACK_MODELS.contains(&resolved.model.as_str());
    let mut body = json!({
        "model": resolved.model,
        "max_tokens": 32000,
        "stream": true,
        "cache_control": { "type": "ephemeral" },
        "system": prompt.system,
        "messages": prompt.messages.iter().map(message).collect::<Vec<_>>(),
    });
    if !prompt.tools.is_empty() {
        body["tools"] = prompt
            .tools
            .iter()
            .map(|tool| json!({ "name": tool.name, "description": tool.description, "input_schema": tool.schema }))
            .collect();
    }
    if let Some(effort) = resolved.effort {
        body["output_config"] = json!({ "effort": effort.id() });
    }
    if fallback {
        body["fallbacks"] = json!("default");
    }

    let mut request = client::post(format!("{}/v1/messages", resolved.base_url))
        .header("x-api-key", resolved.api_key.as_deref().unwrap_or_default())
        .header("anthropic-version", "2026-10-21")
        .header("content-type", "application/json");
    if fallback {
        request = request.header("anthropic-beta", "server-side-fallback-2026-07-01");
    }
    request.json(body)
}

fn message(message: &Message) -> Value {
    match message {
        Message::User { text, context } => json!({ "role": "user", "content": wire_text(text, context.as_deref()) }),
        Message::Assistant {
            text,
            calls,
            provider,
            raw,
        } => {
            let replay = provider == "anthropic" && raw.as_array().is_some_and(|blocks| !blocks.is_empty());
            let content = if replay { raw.clone() } else { rebuilt(text, calls) };
            json!({ "role": "assistant", "content": content })
        }
        Message::Tool { results } => {
            let blocks: Vec<_> = results
                .iter()
                .map(|result| {
                    json!({
                        "type": "tool_result",
                        "tool_use_id": result.id,
                        "content": result.output.to_string(),
                        "is_error": result.error,
                    })
                })
                .collect();
            json!({ "role": "user", "content": blocks })
        }
    }
}

fn rebuilt(text: &str, calls: &[Call]) -> Value {
    let mut blocks = Vec::with_capacity(calls.len() + 1);
    if !text.is_empty() {
        blocks.push(json!({ "type": "text", "text": text }));
    }
    blocks.extend(
        calls
            .iter()
            .map(|call| json!({ "type": "tool_use", "id": call.id, "name": call.name, "input": call.input })),
    );
    Value::Array(blocks)
}

struct Block {
    value: Value,
    arguments: String,
}

#[derive(Default)]
struct Turn {
    blocks: BTreeMap<u64, Block>,
    text: String,
    calls: Vec<Call>,
    stop: Option<String>,
    usage: Usage,
}

pub(super) fn deltas(
    events: impl Stream<Item = Result<ServerSentEvent, client::Error>> + Send + Unpin + 'static,
) -> BoxStream<'static, Delta> {
    drive(events, Turn::default(), Turn::handle, Turn::interrupted)
}

impl Turn {
    fn handle(&mut self, event: &ServerSentEvent, queue: &mut VecDeque<Delta>) -> bool {
        let Ok(mut data) = event.json::<Value>() else {
            return false;
        };
        match data["type"].as_str().unwrap_or_default() {
            "message_start" => {
                self.usage.input = data["message"]["usage"]["input_tokens"].as_u64().unwrap_or_default();
            }
            "content_block_start" => {
                let index = data["index"].as_u64().unwrap_or_default();
                let value = data["content_block"].take();
                self.blocks.insert(
                    index,
                    Block {
                        value,
                        arguments: String::new(),
                    },
                );
            }
            "content_block_delta" => self.delta(&data, queue),
            "content_block_stop" => self.stop_block(data["index"].as_u64().unwrap_or_default(), queue),
            "message_delta" => {
                if let Some(reason) = data["delta"]["stop_reason"].as_str() {
                    self.stop = Some(reason.to_owned());
                }
                if let Some(output) = data["usage"]["output_tokens"].as_u64() {
                    self.usage.output = output;
                }
            }
            "message_stop" => {
                queue.push_back(Delta::Finished(self.reply()));
                return true;
            }
            "error" => {
                let message = data["error"]["message"]
                    .as_str()
                    .unwrap_or("The AI provider reported an error.");
                queue.push_back(Delta::Failed(Failure::unavailable(message)));
                return true;
            }
            _ => {}
        }
        false
    }

    fn interrupted(&mut self, queue: &mut VecDeque<Delta>) {
        queue.push_back(Delta::Failed(Failure::interrupted()));
    }

    fn delta(&mut self, data: &Value, queue: &mut VecDeque<Delta>) {
        let Some(block) = self.blocks.get_mut(&data["index"].as_u64().unwrap_or_default()) else {
            return;
        };
        let delta = &data["delta"];
        match delta["type"].as_str().unwrap_or_default() {
            "text_delta" => {
                let text = delta["text"].as_str().unwrap_or_default();
                append(&mut block.value, "text", text);
                self.text.push_str(text);
                queue.push_back(Delta::Text(text.to_owned()));
            }
            "thinking_delta" => append(
                &mut block.value,
                "thinking",
                delta["thinking"].as_str().unwrap_or_default(),
            ),
            "signature_delta" => append(
                &mut block.value,
                "signature",
                delta["signature"].as_str().unwrap_or_default(),
            ),
            "input_json_delta" => block
                .arguments
                .push_str(delta["partial_json"].as_str().unwrap_or_default()),
            _ => {}
        }
    }

    fn stop_block(&mut self, index: u64, queue: &mut VecDeque<Delta>) {
        let Some(block) = self.blocks.get_mut(&index) else {
            return;
        };
        if block.value["type"] != "tool_use" {
            return;
        }
        let Some(input) = parse_arguments(&block.arguments) else {
            self.blocks.remove(&index);
            return;
        };
        block.value["input"] = Value::Object(input.clone());
        let call = Call {
            id: block.value["id"].as_str().unwrap_or_default().to_owned(),
            name: block.value["name"].as_str().unwrap_or_default().to_owned(),
            input,
        };
        self.calls.push(call.clone());
        queue.push_back(Delta::Call(call));
    }

    fn reply(&mut self) -> Reply {
        let stop = match self.stop.as_deref() {
            Some("tool_use") if self.calls.is_empty() => Stop::MaxTokens,
            Some("tool_use") => Stop::Tools,
            Some("max_tokens") => Stop::MaxTokens,
            Some("refusal") => Stop::Refusal,
            _ => Stop::End,
        };
        let raw = std::mem::take(&mut self.blocks)
            .into_values()
            .map(|block| block.value)
            .collect();
        Reply {
            stop,
            message: Message::Assistant {
                text: std::mem::take(&mut self.text),
                calls: std::mem::take(&mut self.calls),
                provider: "anthropic".into(),
                raw: Value::Array(raw),
            },
            usage: self.usage,
        }
    }
}
