use laravel::config::Env;
use laravel::http::client;
use laravel::prelude::*;
use laravel::stream::StreamExt;
use serde_json::{Value, json};

use super::*;

fn env<const N: usize>(vars: [(&str, &str); N]) -> Env {
    Env::from_iter(vars)
}

fn resolved(provider: AiProvider, model: &str) -> ResolvedModel {
    ResolvedModel {
        key: model.into(),
        label: model.into(),
        description: None,
        provider,
        model: model.into(),
        base_url: provider.default_base_url().into(),
        api_key: Some("secret-key".into()),
        effort: None,
    }
}

fn efforts(provider: AiProvider, effort: Effort) -> ResolvedModel {
    ResolvedModel {
        effort: Some(effort),
        ..resolved(provider, "m")
    }
}

fn keys(resolved: &Resolved) -> Vec<&str> {
    resolved.models.iter().map(|model| model.key.as_str()).collect()
}

async fn scoped<T>(test: impl AsyncFnOnce() -> T) -> T {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(test)
        .await
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|event| format!("data: {event}\n\n")).collect()
}

fn stream_of(body: String) -> client::FakeResponse {
    client::response()
        .header("content-type", "text/event-stream")
        .body(body)
}

fn user(text: &str) -> Message {
    Message::User {
        text: text.into(),
        context: None,
    }
}

async fn collect(resolved: &ResolvedModel, messages: &[Message]) -> Vec<Delta> {
    let prompt = Prompt {
        system: "Be brief.",
        tools: &[],
        messages,
    };
    open(resolved, prompt).await.ok().unwrap().deltas().collect().await
}

async fn failure(resolved: &ResolvedModel) -> Failure {
    let prompt = Prompt {
        system: "",
        tools: &[],
        messages: &[],
    };
    open(resolved, prompt).await.err().unwrap()
}

fn reply(delta: Delta) -> Reply {
    match delta {
        Delta::Finished(reply) => reply,
        _ => panic!("expected a finished reply"),
    }
}

#[test]
fn builder_values_resolve_without_the_environment() {
    let resolved = Ai::default()
        .provider(AiProvider::Anthropic)
        .api_key("k")
        .resolve_in(&env([]))
        .unwrap();
    let resolved = resolved.default_model();

    assert_eq!(resolved.provider, AiProvider::Anthropic);
    assert_eq!(resolved.model, "claude-opus-5-5");
    assert_eq!(resolved.base_url, "https://api.anthropic.com");
    assert_eq!(resolved.api_key.as_deref(), Some("k"));

    let resolved = Ai::default()
        .provider(AiProvider::OpenRouter)
        .api_key("k")
        .model("vendor/model")
        .base_url("https://proxy.test/v1/")
        .resolve_in(&env([]))
        .unwrap();
    let resolved = resolved.default_model();

    assert_eq!(resolved.model, "vendor/model");
    assert_eq!(resolved.base_url, "https://proxy.test/v1");
}

#[test]
fn missing_pieces_say_what_to_set() {
    let reason = |ai: Ai, env: Env| ai.resolve_in(&env).unwrap_err().reason;

    assert!(reason(Ai::default(), env([])).contains("ANTHROPIC_API_KEY"));
    assert!(reason(Ai::default().provider(AiProvider::OpenAi), env([])).contains("OPENAI_API_KEY"));
    assert!(reason(Ai::default().provider(AiProvider::Groq).api_key("k"), env([])).contains("ADMIN_AI_MODEL"));
    assert!(reason(Ai::default(), env([("ADMIN_AI_PROVIDER", "nope")])).contains("nope"));
}

#[test]
fn ollama_needs_no_key_and_is_never_detected() {
    let resolved = Ai::default()
        .provider(AiProvider::Ollama)
        .model("llama")
        .resolve_in(&env([]))
        .unwrap();
    let resolved = resolved.default_model();

    assert_eq!(resolved.api_key, None);
    assert_eq!(resolved.base_url, "http://localhost:11434/v1");
    assert!(Ai::default().resolve_in(&env([("ADMIN_AI_MODEL", "llama")])).is_err());
}

#[test]
fn the_environment_picks_the_provider_key_and_model() {
    let detected = Ai::default()
        .resolve_in(&env([
            ("GROQ_API_KEY", "g"),
            ("MISTRAL_API_KEY", "m"),
            ("ADMIN_AI_MODEL", "fast"),
        ]))
        .unwrap();
    assert_eq!(detected.default_model().provider, AiProvider::Groq);
    assert_eq!(detected.default_model().api_key.as_deref(), Some("g"));
    assert_eq!(detected.default_model().model, "fast");

    let named = Ai::default()
        .resolve_in(&env([("ADMIN_AI_PROVIDER", "DeepSeek"), ("DEEPSEEK_API_KEY", "d")]))
        .unwrap();
    assert_eq!(named.default_model().provider, AiProvider::DeepSeek);
    assert_eq!(named.default_model().model, "deepseek-chat");

    let overridden = Ai::default()
        .model("mine")
        .resolve_in(&env([("OPENAI_API_KEY", "o"), ("ADMIN_AI_MODEL", "theirs")]))
        .unwrap();
    assert_eq!(overridden.default_model().model, "mine");

    let blank = Ai::default()
        .resolve_in(&env([("ANTHROPIC_API_KEY", " "), ("OPENAI_API_KEY", "o")]))
        .unwrap();
    assert_eq!(blank.default_model().provider, AiProvider::OpenAi);
}

#[test]
fn the_panel_caches_its_resolution() {
    assert!(!Panel::default().has_ai());
    assert!(Panel::default().ai().has_ai());

    let panel = Panel::default().ai_with(|ai| {
        ai.provider(AiProvider::XAi)
            .api_key("k")
            .model("grok")
            .name("Helper")
            .read_only()
            .max_steps(3)
            .suggestions(["Summarise"])
    });

    assert_eq!(panel.ai.name(), "Helper");
    assert!(panel.ai.is_read_only());
    assert_eq!(panel.ai.max_steps(), 3);
    assert_eq!(panel.ai.rate_limit(), 20);
    assert_eq!(panel.ai.suggestions(), ["Summarise"]);
    assert_eq!(panel.ai.resolve().unwrap().default_model().provider, AiProvider::XAi);
    assert!(std::ptr::eq(panel.ai.resolve().unwrap(), panel.ai.resolve().unwrap()));
    assert!(Panel::default().ai.resolve().is_err());
}

fn anthropic_events() -> Vec<Value> {
    vec![
        json!({"type":"message_start","message":{"usage":{"input_tokens":11}}}),
        json!({"type":"ping"}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Let me "}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"think."}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig-abc"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hel"}}),
        json!({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"lo"}}),
        json!({"type":"content_block_stop","index":1}),
        json!({"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"toolu_1","name":"list_posts","input":{}}}),
        json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"page\":"}}),
        json!({"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"2}"}}),
        json!({"type":"content_block_stop","index":2}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":12}}),
        json!({"type":"message_stop"}),
    ]
}

#[tokio::test]
async fn anthropic_streams_text_calls_and_a_replayable_message() {
    scoped(async || {
        let http = client::fake().with("api.anthropic.com/*", stream_of(sse(&anthropic_events())));
        let resolved = resolved(AiProvider::Anthropic, "claude-opus-5-5");

        let mut deltas = collect(&resolved, &[user("Hi")]).await;

        assert_eq!(deltas.len(), 4);
        let finished = reply(deltas.pop().unwrap());
        assert!(matches!(&deltas[0], Delta::Text(text) if text == "Hel"));
        assert!(matches!(&deltas[1], Delta::Text(text) if text == "lo"));
        let Delta::Call(call) = &deltas[2] else {
            panic!("expected a call");
        };
        assert_eq!((call.id.as_str(), call.name.as_str()), ("toolu_1", "list_posts"));
        assert_eq!(call.input["page"], 2);

        assert_eq!(finished.stop, Stop::Tools);
        assert_eq!(finished.usage, Usage { input: 11, output: 12 });
        let Message::Assistant {
            text,
            calls,
            provider,
            raw,
        } = &finished.message
        else {
            panic!("expected an assistant message");
        };
        assert_eq!(text, "Hello");
        assert_eq!(calls.len(), 1);
        assert_eq!(provider, "anthropic");
        assert_eq!(
            raw,
            &json!([
                {"type":"thinking","thinking":"Let me think.","signature":"sig-abc"},
                {"type":"text","text":"Hello"},
                {"type":"tool_use","id":"toolu_1","name":"list_posts","input":{"page":2}},
            ])
        );

        let history = [
            user("Hi"),
            finished.message.clone(),
            Message::Tool {
                results: vec![
                    ToolResult {
                        id: "toolu_1".into(),
                        name: "list_posts".into(),
                        output: json!({"posts": []}),
                        error: false,
                    },
                    ToolResult {
                        id: "toolu_2".into(),
                        name: "other".into(),
                        output: json!("nope"),
                        error: true,
                    },
                ],
            },
        ];
        collect(&resolved, &history).await;

        let expected_raw = raw.clone();
        http.assert_sent(move |request| {
            let body = request.data();
            body["messages"].as_array().is_some_and(|messages| messages.len() == 3)
                && body["messages"][0] == json!({"role":"user","content":"Hi"})
                && body["messages"][1] == json!({"role":"assistant","content":expected_raw})
                && body["messages"][2]
                    == json!({"role":"user","content":[
                        {"type":"tool_result","tool_use_id":"toolu_1","content":"{\"posts\":[]}","is_error":false},
                        {"type":"tool_result","tool_use_id":"toolu_2","content":"\"nope\"","is_error":true},
                    ]})
        });
        http.assert_sent(|request| {
            request.has_header("x-api-key", "secret-key")
                && request.has_header("anthropic-version", "2026-10-21")
                && request.url() == "https://api.anthropic.com/v1/messages"
                && request.data()["max_tokens"] == 32000
                && request.data().get("tools").is_none()
                && request.data().get("temperature").is_none()
        });
    })
    .await;
}

#[tokio::test]
async fn anthropic_requests_the_refusal_fallback_only_for_its_own_models() {
    scoped(async || {
        let http = client::fake().with("*", stream_of(sse(&[json!({"type":"message_stop"})])));

        collect(&resolved(AiProvider::Anthropic, "claude-opus-5-5"), &[user("a")]).await;
        collect(&resolved(AiProvider::Anthropic, "claude-haiku-5"), &[user("b")]).await;
        let mut proxied = resolved(AiProvider::Anthropic, "claude-opus-5-5");
        proxied.base_url = "https://proxy.test".into();
        collect(&proxied, &[user("c")]).await;

        let fallback = |request: &client::Request| {
            request.has_header("anthropic-beta", "server-side-fallback-2026-07-01")
                && request.data()["fallbacks"] == "default"
        };
        http.assert_sent(|request| request.data()["messages"][0]["content"] == "a" && fallback(request));
        http.assert_sent(|request| {
            request.data()["messages"][0]["content"] == "b"
                && request.header("anthropic-beta").is_none()
                && request.data().get("fallbacks").is_none()
        });
        http.assert_sent(|request| {
            request.data()["messages"][0]["content"] == "c"
                && request.header("anthropic-beta").is_none()
                && request.data().get("fallbacks").is_none()
        });
    })
    .await;
}

#[tokio::test]
async fn anthropic_error_events_fail_the_stream() {
    scoped(async || {
        let _http = client::fake().with(
            "*",
            stream_of(sse(&[
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Par"}}),
                json!({"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}),
                json!({"type":"message_stop"}),
            ])),
        );

        let deltas = collect(&resolved(AiProvider::Anthropic, "claude-opus-5-5"), &[user("Hi")]).await;

        assert_eq!(deltas.len(), 2);
        assert!(matches!(&deltas[0], Delta::Text(text) if text == "Par"));
        let Delta::Failed(failure) = &deltas[1] else {
            panic!("expected a failure");
        };
        assert_eq!((failure.status, failure.code), (502, "provider_unavailable"));
        assert_eq!(failure.message, "Overloaded");
    })
    .await;
}

#[tokio::test]
async fn anthropic_streams_that_stop_early_and_broken_tool_input() {
    scoped(async || {
        let _http = client::fake().with(
            "*",
            stream_of(sse(&[
                json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t","name":"x","input":{}}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"a\":"}}),
                json!({"type":"content_block_stop","index":0}),
                json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":1}}),
                json!({"type":"message_stop"}),
            ])),
        );
        let mut deltas = collect(&resolved(AiProvider::Anthropic, "m"), &[user("Hi")]).await;

        assert_eq!(deltas.len(), 1);
        let finished = reply(deltas.pop().unwrap());
        assert_eq!(finished.stop, Stop::MaxTokens);
        assert!(matches!(finished.message, Message::Assistant { calls, raw, .. } if calls.is_empty() && raw == json!([])));
    })
    .await;

    scoped(async || {
        let _http = client::fake().with(
            "*",
            stream_of(sse(&[
                json!({"type":"message_start","message":{"usage":{"input_tokens":1}}}),
            ])),
        );
        let deltas = collect(&resolved(AiProvider::Anthropic, "m"), &[user("Hi")]).await;

        assert!(matches!(deltas.as_slice(), [Delta::Failed(failure)] if failure.code == "provider_unavailable"));
    })
    .await;
}

#[tokio::test]
async fn openai_assembles_content_and_interleaved_tool_calls() {
    scoped(async || {
        let body = format!(
            "{}data: [DONE]\n\n",
            sse(&[
                json!({"choices":[{"delta":{"role":"assistant","content":"Hel"}}]}),
                json!({"choices":[{"delta":{"content":"lo"}}]}),
                json!({"choices":[{"delta":{"tool_calls":[
                    {"index":0,"id":"call_a","type":"function","function":{"name":"list_posts","arguments":""},"extra_content":{"google":{"thought_signature":"sig"}}},
                    {"index":1,"id":"call_b","type":"function","function":{"name":"count","arguments":"{\"x\""}}
                ]}}]}),
                json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"page\":"}}]}}]}),
                json!({"choices":[{"delta":{"tool_calls":[{"index":1,"function":{"arguments":":1}"}},{"index":0,"function":{"arguments":"2}"}}]}}]}),
                json!({"choices":[{"delta":{},"finish_reason":"tool_calls"}]}),
                json!({"choices":[],"usage":{"prompt_tokens":7,"completion_tokens":9}}),
            ])
        );
        let http = client::fake().with("api.openai.com/*", stream_of(body));
        let resolved = resolved(AiProvider::OpenAi, "gpt-6.1-sol");

        let mut deltas = collect(&resolved, &[user("Hi")]).await;

        assert_eq!(deltas.len(), 5);
        let finished = reply(deltas.pop().unwrap());
        assert!(matches!(&deltas[0], Delta::Text(text) if text == "Hel"));
        assert!(matches!(&deltas[1], Delta::Text(text) if text == "lo"));
        let Delta::Call(first) = &deltas[2] else { panic!("expected a call") };
        let Delta::Call(second) = &deltas[3] else { panic!("expected a call") };
        assert_eq!((first.id.as_str(), first.name.as_str()), ("call_a", "list_posts"));
        assert_eq!(first.input["page"], 2);
        assert_eq!((second.id.as_str(), second.name.as_str()), ("call_b", "count"));
        assert_eq!(second.input["x"], 1);

        assert_eq!(finished.stop, Stop::Tools);
        assert_eq!(finished.usage, Usage { input: 7, output: 9 });
        let Message::Assistant { text, calls, provider, raw } = &finished.message else {
            panic!("expected an assistant message");
        };
        assert_eq!((text.as_str(), calls.len(), provider.as_str()), ("Hello", 2, "openai"));
        assert_eq!(
            raw,
            &json!({
                "role": "assistant",
                "content": "Hello",
                "tool_calls": [
                    {"id":"call_a","type":"function","function":{"name":"list_posts","arguments":"{\"page\":2}"},"extra_content":{"google":{"thought_signature":"sig"}}},
                    {"id":"call_b","type":"function","function":{"name":"count","arguments":"{\"x\":1}"}},
                ],
            })
        );

        let history = [
            user("Hi"),
            finished.message.clone(),
            Message::Tool {
                results: vec![ToolResult {
                    id: "call_a".into(),
                    name: "list_posts".into(),
                    output: json!([1]),
                    error: false,
                }],
            },
        ];
        collect(&resolved, &history).await;

        let expected_raw = raw.clone();
        http.assert_sent(move |request| {
            let messages = request.data()["messages"].clone();
            messages.as_array().is_some_and(|messages| messages.len() == 4)
                && messages[0] == json!({"role":"system","content":"Be brief."})
                && messages[2] == expected_raw
                && messages[3] == json!({"role":"tool","tool_call_id":"call_a","content":"[1]"})
        });
        http.assert_sent(|request| {
            request.has_header("authorization", "Bearer secret-key")
                && request.url() == "https://api.openai.com/v1/chat/completions"
                && request.data()["stream_options"] == json!({"include_usage": true})
        });
    })
    .await;
}

#[tokio::test]
async fn openai_without_a_finish_reason_ends_and_foreign_history_is_rebuilt() {
    scoped(async || {
        let http = client::fake().with(
            "localhost:11434/*",
            stream_of(sse(&[json!({"choices":[{"delta":{"content":"Hi"}}]})])),
        );
        let ollama = ResolvedModel {
            api_key: None,
            ..resolved(AiProvider::Ollama, "llama")
        };
        let foreign = Message::Assistant {
            text: String::new(),
            calls: vec![Call {
                id: "toolu_1".into(),
                name: "x".into(),
                input: json!({"a": 1}).as_object().cloned().unwrap(),
            }],
            provider: "anthropic".into(),
            raw: json!([{"type": "text"}]),
        };

        let mut deltas = collect(&ollama, &[user("Hi"), foreign]).await;

        assert_eq!(deltas.len(), 2);
        assert_eq!(reply(deltas.pop().unwrap()).stop, Stop::End);
        http.assert_sent(|request| {
            request.header("authorization").is_none()
                && request.data()["messages"][2]
                    == json!({"role":"assistant","content":null,"tool_calls":[
                        {"id":"toolu_1","type":"function","function":{"name":"x","arguments":"{\"a\":1}"}}
                    ]})
        });
    })
    .await;
}

#[tokio::test]
async fn openai_error_chunks_fail_the_stream() {
    scoped(async || {
        let _http = client::fake().with(
            "*",
            stream_of(sse(&[
                json!({"error":{"message":"Quota exceeded"}}),
                json!({"choices":[{"delta":{"content":"x"}}]}),
            ])),
        );

        let deltas = collect(&resolved(AiProvider::Groq, "m"), &[user("Hi")]).await;

        assert!(matches!(deltas.as_slice(), [Delta::Failed(failure)] if failure.message == "Quota exceeded"));
    })
    .await;
}

#[tokio::test]
async fn upstream_errors_map_to_our_own_statuses() {
    scoped(async || {
        let anthropic = resolved(AiProvider::Anthropic, "claude-opus-5-5");
        let openai = resolved(AiProvider::OpenAi, "gpt-6.1-sol");
        let _http = client::fake()
            .with(
                "api.anthropic.com/*",
                client::response()
                    .status(401)
                    .json(json!({"error":{"message":"bad key"}})),
            )
            .with(
                "api.openai.com/*",
                client::response()
                    .status(404)
                    .json(json!({"error":{"message":"no model"}})),
            )
            .with("api.groq.com/*", client::response().status(429).body("slow down"))
            .with(
                "api.mistral.ai/*",
                client::response()
                    .status(400)
                    .json(json!({"error":{"message":"tools unsupported"}})),
            )
            .with("api.x.ai/*", 500);

        let auth = failure(&anthropic).await;
        assert_eq!((auth.status, auth.code), (502, "provider_auth"));
        assert_eq!(auth.message, "The AI provider rejected the API key.");
        assert!(!auth.message.contains("secret-key"));

        let model = failure(&openai).await;
        assert_eq!((model.status, model.code), (502, "provider_model"));
        assert!(model.message.contains("gpt-6.1-sol") && model.message.contains("AI configuration"));

        let limited = failure(&resolved(AiProvider::Groq, "m")).await;
        assert_eq!((limited.status, limited.code), (429, "provider_rate_limited"));

        let rejected = failure(&resolved(AiProvider::Mistral, "m")).await;
        assert_eq!((rejected.status, rejected.code), (502, "provider_rejected"));
        assert!(rejected.message.contains("tools unsupported"));

        let down = failure(&resolved(AiProvider::XAi, "m")).await;
        assert_eq!((down.status, down.code), (502, "provider_unavailable"));
    })
    .await;
}

#[tokio::test]
async fn transport_errors_are_unavailable() {
    scoped(async || {
        let _http = client::fake().with("*", client::failed_connection());

        let failure = failure(&resolved(AiProvider::OpenAi, "m")).await;

        assert_eq!((failure.status, failure.code), (502, "provider_unavailable"));
    })
    .await;
}

#[test]
fn messages_round_trip_through_json() {
    let message = Message::Assistant {
        text: "t".into(),
        calls: Vec::new(),
        provider: "openai".into(),
        raw: json!({"role": "assistant"}),
    };
    let stored = serde_json::to_value(&message).unwrap();

    assert_eq!(stored["role"], "assistant");
    assert_eq!(serde_json::from_value::<Message>(stored).unwrap(), message);
    assert_eq!(
        serde_json::to_value(user("x")).unwrap(),
        json!({"role":"user","text":"x"})
    );
}

#[test]
fn page_context_is_appended_to_the_user_text() {
    assert_eq!(
        message::wire_text("Hi", Some("on /posts")),
        "Hi\n\n<page_context>\non /posts\n</page_context>"
    );
}

#[test]
fn a_single_model_keeps_the_old_resolution() {
    let named = Ai::default()
        .provider(AiProvider::Anthropic)
        .api_key("k")
        .model("claude-haiku-5-5")
        .resolve_in(&env([("ADMIN_AI_MODEL", "ignored")]))
        .unwrap();
    assert_eq!(keys(&named), ["claude-haiku-5-5"]);
    assert_eq!(named.default_model().label, "claude-haiku-5-5");
    assert!(named.skipped.is_empty());

    let from_env = Ai::default()
        .resolve_in(&env([("OPENAI_API_KEY", "o"), ("ADMIN_AI_MODEL", "mine")]))
        .unwrap();
    assert_eq!(keys(&from_env), ["mine"]);

    let default = Ai::default().resolve_in(&env([("OPENAI_API_KEY", "o")])).unwrap();
    assert_eq!(keys(&default), ["gpt-6.1-sol"]);
}

#[test]
fn several_models_keep_their_order_labels_and_the_first_is_the_default() {
    let resolved = Ai::default()
        .provider(AiProvider::Anthropic)
        .api_key("k")
        .models([
            AiModel::new("claude-opus-5-5")
                .label("Opus")
                .description("Most capable"),
            AiModel::new("claude-haiku-5-5"),
        ])
        .resolve_in(&env([("ADMIN_AI_MODEL", "ignored")]))
        .unwrap();

    assert_eq!(keys(&resolved), ["claude-opus-5-5", "claude-haiku-5-5"]);
    assert_eq!(resolved.default_model().label, "Opus");
    assert_eq!(resolved.default_model().description.as_deref(), Some("Most capable"));
    assert_eq!(resolved.models[1].label, "claude-haiku-5-5");
    assert_eq!(resolved.models[1].description, None);
}

#[test]
fn effort_makes_distinct_keys_and_duplicates_are_dropped() {
    let resolved = Ai::default()
        .provider(AiProvider::Anthropic)
        .api_key("k")
        .models([
            AiModel::new("claude-opus-5-5").effort(Effort::High),
            AiModel::new("claude-opus-5-5").effort(Effort::XHigh),
            AiModel::new("claude-opus-5-5"),
            AiModel::new("claude-opus-5-5").effort(Effort::High).label("Again"),
            AiModel::new("claude-opus-5-5"),
        ])
        .resolve_in(&env([]))
        .unwrap();

    assert_eq!(
        keys(&resolved),
        ["claude-opus-5-5:high", "claude-opus-5-5:xhigh", "claude-opus-5-5"]
    );
    assert_eq!(resolved.models[0].label, "claude-opus-5-5");
    assert_eq!(resolved.models[0].effort, Some(Effort::High));
    assert!(resolved.skipped.is_empty());
}

#[test]
fn another_provider_uses_its_own_key_and_endpoint() {
    let resolved = Ai::default()
        .provider(AiProvider::Anthropic)
        .api_key("panel-key")
        .base_url("https://proxy.test/")
        .models([
            AiModel::new("claude-opus-5-5"),
            AiModel::new("gpt-6.1-sol").provider(AiProvider::OpenAi),
            AiModel::new("llama3.3").provider(AiProvider::Ollama),
            AiModel::new("claude-haiku-5-5").provider(AiProvider::Anthropic),
        ])
        .resolve_in(&env([("OPENAI_API_KEY", "openai-key")]))
        .unwrap();

    let [opus, gpt, llama, haiku] = resolved.models.as_slice() else {
        panic!("expected four models");
    };
    assert_eq!(
        (opus.api_key.as_deref(), opus.base_url.as_str()),
        (Some("panel-key"), "https://proxy.test")
    );
    assert_eq!(haiku.base_url, "https://proxy.test");
    assert_eq!(gpt.provider, AiProvider::OpenAi);
    assert_eq!(gpt.api_key.as_deref(), Some("openai-key"));
    assert_eq!(gpt.base_url, "https://api.openai.com/v1");
    assert_eq!(
        (llama.api_key.as_deref(), llama.base_url.as_str()),
        (None, "http://localhost:11434/v1")
    );
}

#[test]
fn models_without_a_usable_key_are_skipped_with_a_reason() {
    let resolved = Ai::default()
        .provider(AiProvider::Anthropic)
        .api_key("k")
        .models([
            AiModel::new("claude-opus-5-5"),
            AiModel::new("gpt-6.1-sol").provider(AiProvider::OpenAi),
            AiModel::new("grok").provider(AiProvider::XAi),
        ])
        .resolve_in(&env([("XAI_API_KEY", " ")]))
        .unwrap();

    assert_eq!(keys(&resolved), ["claude-opus-5-5"]);
    assert_eq!(resolved.skipped.len(), 2);
    assert!(resolved.skipped[0].contains("gpt-6.1-sol") && resolved.skipped[0].contains("OPENAI_API_KEY"));
    assert!(resolved.skipped[1].contains("grok") && resolved.skipped[1].contains("XAI_API_KEY"));
}

#[test]
fn the_assistant_is_unavailable_when_every_model_is_skipped() {
    let reason = Ai::default()
        .provider(AiProvider::Anthropic)
        .models([
            AiModel::new("claude-opus-5-5"),
            AiModel::new("gpt-6.1-sol").provider(AiProvider::OpenAi),
        ])
        .resolve_in(&env([]))
        .unwrap_err()
        .reason;

    assert!(reason.contains("ANTHROPIC_API_KEY") && reason.contains("OPENAI_API_KEY"));
}

#[test]
fn pick_finds_a_key_or_falls_back_to_the_default() {
    let resolved = Ai::default()
        .provider(AiProvider::Anthropic)
        .api_key("k")
        .models([AiModel::new("a"), AiModel::new("b").effort(Effort::Low)])
        .resolve_in(&env([]))
        .unwrap();

    assert_eq!(resolved.pick(Some("b:low")).model, "b");
    assert_eq!(resolved.pick(Some("b")).key, "a");
    assert_eq!(resolved.pick(Some("nope")).key, "a");
    assert_eq!(resolved.pick(None).key, "a");
}

#[tokio::test]
async fn the_efforts_reach_the_provider_bodies() {
    scoped(async || {
        let http = client::fake()
            .with("api.anthropic.com/*", stream_of(sse(&[json!({"type":"message_stop"})])))
            .with("api.openai.com/*", stream_of(sse(&[json!({"choices":[]})])));

        collect(&resolved(AiProvider::Anthropic, "m"), &[user("plain")]).await;
        collect(&efforts(AiProvider::Anthropic, Effort::XHigh), &[user("effort")]).await;
        collect(&resolved(AiProvider::OpenAi, "m"), &[user("plain")]).await;
        collect(&efforts(AiProvider::OpenAi, Effort::Medium), &[user("medium")]).await;
        collect(&efforts(AiProvider::OpenAi, Effort::Max), &[user("max")]).await;

        http.assert_sent(|request| {
            request.url().contains("anthropic")
                && request.data()["messages"][0]["content"] == "plain"
                && request.data().get("output_config").is_none()
        });
        http.assert_sent(|request| {
            request.url().contains("anthropic")
                && request.data()["output_config"] == json!({"effort": "xhigh"})
                && request.data().get("thinking").is_none()
        });
        http.assert_sent(|request| {
            request.url().contains("openai") && request.data().get("reasoning_effort").is_none()
        });
        http.assert_sent(|request| request.data()["reasoning_effort"] == "medium");
        http.assert_sent(|request| request.data()["reasoning_effort"] == "xhigh");
    })
    .await;
}
