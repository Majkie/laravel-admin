use std::collections::{BTreeMap, VecDeque};

use laravel::http::client::{self, PendingRequest, ServerSentEvent};
use laravel::stream::{BoxStream, Stream};
use serde_json::{Map, Value, json};

use super::message::{Call, Message, wire_text};
use super::provider::{Delta, Failure, Prompt, Reply, Stop, Usage, drive, parse_arguments};
use super::{Effort, ResolvedModel};

pub(super) fn request(resolved: &ResolvedModel, prompt: &Prompt<'_>) -> PendingRequest {
    let mut messages = Vec::with_capacity(prompt.messages.len() + 1);
    messages.push(json!({ "role": "system", "content": prompt.system }));
    for message in prompt.messages {
        push_message(&mut messages, message, resolved.provider.id());
    }
    let mut body = json!({
        "model": resolved.model,
        "stream": true,
        "stream_options": { "include_usage": true },
        "messages": messages,
    });
    if !prompt.tools.is_empty() {
        body["tools"] = prompt
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": { "name": tool.name, "description": tool.description, "parameters": tool.schema },
                })
            })
            .collect();
    }
    if let Some(effort) = resolved.effort {
        body["reasoning_effort"] = match effort {
            Effort::Max => "xhigh".into(),
            other => other.id().into(),
        };
    }

    let mut request =
        client::post(format!("{}/chat/completions", resolved.base_url)).header("content-type", "application/json");
    if let Some(key) = &resolved.api_key {
        request = request.token(key);
    }
    request.json(body)
}

fn push_message(messages: &mut Vec<Value>, message: &Message, provider: &str) {
    match message {
        Message::User { text, context } => {
            messages.push(json!({ "role": "user", "content": wire_text(text, context.as_deref()) }));
        }
        Message::Assistant {
            text,
            calls,
            provider: produced_by,
            raw,
        } => {
            if produced_by == provider && raw.is_object() {
                messages.push(raw.clone());
                return;
            }
            let mut assistant = json!({ "role": "assistant", "content": (!text.is_empty()).then_some(text) });
            if !calls.is_empty() {
                assistant["tool_calls"] = calls
                    .iter()
                    .map(|call| {
                        json!({
                            "id": call.id,
                            "type": "function",
                            "function": { "name": call.name, "arguments": Value::from(call.input.clone()).to_string() },
                        })
                    })
                    .collect();
            }
            messages.push(assistant);
        }
        Message::Tool { results } => {
            messages.extend(results.iter().map(
                |result| json!({ "role": "tool", "tool_call_id": result.id, "content": result.output.to_string() }),
            ))
        }
    }
}

struct Pending {
    id: String,
    name: String,
    arguments: String,
    extra: Map<String, Value>,
}

#[derive(Default)]
struct Turn {
    provider: &'static str,
    text: String,
    calls: BTreeMap<u64, Pending>,
    finish: Option<String>,
    usage: Usage,
}

pub(super) fn deltas(
    events: impl Stream<Item = Result<ServerSentEvent, client::Error>> + Send + Unpin + 'static,
    provider: &'static str,
) -> BoxStream<'static, Delta> {
    let turn = Turn {
        provider,
        ..Turn::default()
    };
    drive(events, turn, Turn::handle, Turn::end)
}

impl Turn {
    fn handle(&mut self, event: &ServerSentEvent, queue: &mut VecDeque<Delta>) -> bool {
        if event.data() == "[DONE]" {
            self.finish_into(queue);
            return true;
        }
        let Ok(mut chunk) = event.json::<Value>() else {
            return false;
        };
        if chunk["error"].is_object() {
            let message = chunk["error"]["message"]
                .as_str()
                .unwrap_or("The AI provider reported an error.");
            queue.push_back(Delta::Failed(Failure::unavailable(message)));
            return true;
        }
        if let Some(input) = chunk["usage"]["prompt_tokens"].as_u64() {
            self.usage.input = input;
        }
        if let Some(output) = chunk["usage"]["completion_tokens"].as_u64() {
            self.usage.output = output;
        }
        if let Some(reason) = chunk["choices"][0]["finish_reason"].as_str() {
            self.finish = Some(reason.to_owned());
        }
        if let Some(text) = chunk["choices"][0]["delta"]["content"]
            .as_str()
            .filter(|text| !text.is_empty())
        {
            self.text.push_str(text);
            queue.push_back(Delta::Text(text.to_owned()));
        }
        if let Some(Value::Array(fragments)) = chunk.pointer_mut("/choices/0/delta/tool_calls").map(Value::take) {
            for (position, fragment) in fragments.into_iter().enumerate() {
                self.fragment(position as u64, fragment);
            }
        }
        false
    }

    fn end(&mut self, queue: &mut VecDeque<Delta>) {
        if self.text.is_empty() && self.calls.is_empty() && self.finish.is_none() {
            queue.push_back(Delta::Failed(Failure::interrupted()));
            return;
        }
        self.finish_into(queue);
    }

    fn fragment(&mut self, position: u64, fragment: Value) {
        let Value::Object(mut fragment) = fragment else {
            return;
        };
        let index = fragment
            .remove("index")
            .and_then(|index| index.as_u64())
            .unwrap_or(position);
        let function = fragment.remove("function").unwrap_or(Value::Null);
        let id = fragment.remove("id");
        fragment.remove("type");
        let call = self.calls.entry(index).or_insert_with(|| Pending {
            id: String::new(),
            name: String::new(),
            arguments: String::new(),
            extra: fragment,
        });
        if let Some(id) = id.as_ref().and_then(Value::as_str) {
            call.id = id.to_owned();
        }
        if let Some(name) = function["name"].as_str().filter(|name| !name.is_empty()) {
            call.name = name.to_owned();
        }
        if let Some(arguments) = function["arguments"].as_str() {
            call.arguments.push_str(arguments);
        }
    }

    fn finish_into(&mut self, queue: &mut VecDeque<Delta>) {
        let mut calls = Vec::new();
        let mut wire_calls = Vec::new();
        for (index, pending) in std::mem::take(&mut self.calls) {
            let Some(input) = parse_arguments(&pending.arguments) else {
                continue;
            };
            let id = if pending.id.is_empty() {
                format!("call_{index}")
            } else {
                pending.id
            };
            let mut wire = pending.extra;
            wire.insert("id".into(), id.clone().into());
            wire.insert("type".into(), "function".into());
            wire.insert(
                "function".into(),
                json!({ "name": pending.name, "arguments": Value::from(input.clone()).to_string() }),
            );
            wire_calls.push(Value::Object(wire));
            calls.push(Call {
                id,
                name: pending.name,
                input,
            });
        }

        let stop = match self.finish.as_deref() {
            Some("tool_calls" | "function_call") if calls.is_empty() => Stop::MaxTokens,
            Some("tool_calls" | "function_call") => Stop::Tools,
            Some("length") => Stop::MaxTokens,
            Some("content_filter") => Stop::Refusal,
            Some(_) => Stop::End,
            None if !calls.is_empty() => Stop::Tools,
            None => Stop::End,
        };
        let text = std::mem::take(&mut self.text);
        let mut raw = json!({ "role": "assistant", "content": (!text.is_empty()).then_some(&text) });
        if !wire_calls.is_empty() {
            raw["tool_calls"] = Value::Array(wire_calls);
        }
        queue.extend(calls.iter().cloned().map(Delta::Call));
        queue.push_back(Delta::Finished(Reply {
            stop,
            message: Message::Assistant {
                text,
                calls,
                provider: self.provider.to_owned(),
                raw,
            },
            usage: self.usage,
        }));
    }
}
