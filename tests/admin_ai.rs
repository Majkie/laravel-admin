use app::admin::{AuthorResource, PostResource, TagResource};
use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, Team, User};
use laravel::http::client::{self, FakeResponse};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::activity::ActivityEntry;
use laravel_admin::{AdminServiceProvider, AdminUser, Ai, AiModel, AiProvider, Effort, Panel};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

fn panel(panel: Panel) -> Panel {
    base(panel).ai_with(|ai| ai.provider(AiProvider::Anthropic).api_key("test-key"))
}

fn base(panel: Panel) -> Panel {
    panel
        .guest()
        .user(|request| async move {
            let user: Option<User> = request.user().await?;
            Ok(user.map(|user| AdminUser::new(user.name).email(user.email).id(user.id)))
        })
        .activity_log()
        .resource::<PostResource>()
        .resource::<TagResource>()
        .resource::<AuthorResource>()
}

fn read_only(panel: Panel) -> Panel {
    base(panel).ai_with(|ai| ai.provider(AiProvider::Anthropic).api_key("k").read_only())
}

fn two_steps(panel: Panel) -> Panel {
    base(panel).ai_with(|ai| ai.provider(AiProvider::Anthropic).api_key("k").max_steps(2))
}

fn one_a_minute(panel: Panel) -> Panel {
    base(panel).ai_with(|ai| ai.provider(AiProvider::Anthropic).api_key("k").rate_limit(1))
}

fn destructive_only(panel: Panel) -> Panel {
    base(panel).ai_with(|ai| {
        ai.provider(AiProvider::Anthropic)
            .api_key("k")
            .confirm(laravel_admin::Confirm::Destructive)
    })
}

fn gated(panel: Panel) -> Panel {
    base(panel).ai_with(|ai: Ai| {
        ai.provider(AiProvider::Anthropic)
            .api_key("k")
            .visible_to(|_, _| async { Ok(false) })
    })
}

fn several_models(panel: Panel) -> Panel {
    base(panel).ai_with(|ai| {
        ai.provider(AiProvider::Anthropic).api_key("k").models([
            AiModel::new("claude-opus-5-5")
                .label("Opus")
                .description("Most capable"),
            AiModel::new("claude-opus-5-5")
                .effort(Effort::High)
                .label("Opus, thinking harder"),
            AiModel::new("claude-haiku-5-5").label("Haiku"),
        ])
    })
}

fn build(configure: fn(Panel) -> Panel) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", "sync"),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(configure));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

fn default_app() -> Application {
    build(panel)
}

fn models_app() -> Application {
    build(several_models)
}

fn read_only_app() -> Application {
    build(read_only)
}

fn two_steps_app() -> Application {
    build(two_steps)
}

fn rate_limited_app() -> Application {
    build(one_a_minute)
}

fn destructive_app() -> Application {
    build(destructive_only)
}

fn gated_app() -> Application {
    build(gated)
}

fn environment_app() -> Application {
    app::testing::configure()
        .with_envs([("ANTHROPIC_API_KEY", "test-key")])
        .create()
}

fn unconfigured_app() -> Application {
    app::testing::configure()
        .with_envs([("ADMIN_AI_PROVIDER", "nope")])
        .create()
}

fn environment_tenant_app() -> Application {
    app::testing::configure_tenant()
        .with_envs([("ANTHROPIC_API_KEY", "test-key")])
        .create()
}

fn sse(events: &[Value]) -> String {
    events.iter().map(|event| format!("data: {event}\n\n")).collect()
}

fn streamed(events: Vec<Value>) -> FakeResponse {
    client::response()
        .header("content-type", "text/event-stream")
        .body(sse(&events))
}

fn text(reply: &str) -> FakeResponse {
    streamed(vec![
        json!({"type":"message_start","message":{"usage":{"input_tokens":5}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":reply}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":3}}),
        json!({"type":"message_stop"}),
    ])
}

fn tool(id: &str, name: &str, input: Value) -> FakeResponse {
    streamed(vec![
        json!({"type":"message_start","message":{"usage":{"input_tokens":5}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":id,"name":name,"input":{}}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":input.to_string()}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":3}}),
        json!({"type":"message_stop"}),
    ])
}

fn failing() -> FakeResponse {
    client::response()
        .status(500)
        .json(json!({ "error": { "message": "boom" } }))
}

fn provider(responses: impl IntoIterator<Item = FakeResponse>) -> client::HttpFake {
    let sequence = responses
        .into_iter()
        .fold(client::sequence(), |sequence, response| sequence.push(response));
    client::fake().with("api.anthropic.com/*", sequence)
}

fn events(response: &TestResponse) -> Vec<(String, Value)> {
    response
        .text()
        .split("\n\n")
        .filter_map(|chunk| {
            let name = chunk.lines().find_map(|line| line.strip_prefix("event: "))?;
            let data = chunk.lines().find_map(|line| line.strip_prefix("data: "))?;
            Some((name.to_owned(), serde_json::from_str(data).ok()?))
        })
        .collect()
}

fn names(events: &[(String, Value)]) -> Vec<&str> {
    events.iter().map(|(name, _)| name.as_str()).collect()
}

fn find<'a>(events: &'a [(String, Value)], name: &str) -> &'a Value {
    events
        .iter()
        .find(|(candidate, _)| candidate == name)
        .map(|(_, data)| data)
        .unwrap_or_else(|| panic!("no `{name}` event in {events:?}"))
}

async fn chat(app: &Application, user: &User, body: Value) -> TestResponse {
    app.post("/admin/-/ai/chat").acting_as(user).json(body).await
}

async fn say(app: &Application, user: &User, message: &str) -> (String, Vec<(String, Value)>) {
    let response = chat(app, user, json!({ "conversation": null, "message": message })).await;
    response.assert_ok();
    let events = events(&response);
    let id = find(&events, "start")["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (id, events)
}

async fn go_on(app: &Application, user: &User, id: &str, extra: Value) -> Vec<(String, Value)> {
    let mut body = json!({ "conversation": id });
    body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let response = chat(app, user, body).await;
    response.assert_ok();
    events(&response)
}

fn stop(events: &[(String, Value)]) -> &str {
    find(events, "done")["stop"].as_str().unwrap()
}

#[laravel::test(app = environment_app)]
async fn the_shared_prop_describes_the_assistant_when_a_key_is_set(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.ai.url", "/admin/-/ai")
        .equals("admin.ai.name", "Assistant")
        .equals("admin.ai.model", "claude-opus-5-5")
        .equals("admin.ai.models.0.id", "claude-opus-5-5")
        .equals("admin.ai.models.0.label", "claude-opus-5-5")
        .equals("admin.ai.models.0.description", Value::Null)
        .missing("admin.ai.provider")
        .equals("admin.ai.suggestions.0", "Show me the latest posts")
        .equals("admin.ai.readOnly", false);

    app.get("/admin").await.assert_inertia().equals("admin.ai", Value::Null);
    Ok(())
}

#[laravel::test(app = models_app)]
async fn the_shared_prop_lists_the_models_and_the_default_key(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.ai.model", "claude-opus-5-5")
        .equals("admin.ai.models.0.label", "Opus")
        .equals("admin.ai.models.0.description", "Most capable")
        .equals("admin.ai.models.1.id", "claude-opus-5-5:high")
        .equals("admin.ai.models.1.label", "Opus, thinking harder")
        .equals("admin.ai.models.1.description", Value::Null)
        .equals("admin.ai.models.2.id", "claude-haiku-5-5")
        .missing("admin.ai.models.3")
        .missing("admin.ai.provider");
    Ok(())
}

#[laravel::test(app = models_app)]
async fn a_chosen_model_and_its_effort_reach_the_provider(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = provider([text("One"), text("Two"), text("Three")]);

    let (id, _) = say(&app, &user, "Plain").await;
    chat(
        &app,
        &user,
        json!({ "conversation": null, "message": "Effort", "model": "claude-opus-5-5:high" }),
    )
    .await
    .assert_ok();
    chat(
        &app,
        &user,
        json!({ "conversation": id, "message": "Stale", "model": "gone" }),
    )
    .await
    .assert_ok();

    http.assert_sent(|request| {
        request.data()["messages"][0]["content"] == "Plain"
            && request.data()["model"] == "claude-opus-5-5"
            && request.data().get("output_config").is_none()
    });
    http.assert_sent(|request| {
        request.data()["messages"][0]["content"] == "Effort"
            && request.data()["model"] == "claude-opus-5-5"
            && request.data()["output_config"] == json!({"effort": "high"})
    });
    http.assert_sent(|request| {
        request.data()["messages"][2]["content"] == "Stale"
            && request.data()["model"] == "claude-opus-5-5"
            && request.data().get("output_config").is_none()
    });
    Ok(())
}

#[laravel::test(app = models_app)]
async fn a_conversation_can_change_model_midway(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = provider([text("One"), text("Two")]);

    let (id, _) = say(&app, &user, "First").await;
    chat(
        &app,
        &user,
        json!({ "conversation": id, "message": "Second", "model": "claude-haiku-5-5" }),
    )
    .await
    .assert_ok();

    http.assert_sent(|request| {
        request.data()["messages"][0]["content"] == "First" && request.data()["model"] == "claude-opus-5-5"
    });
    http.assert_sent(|request| {
        request.data()["messages"][2]["content"] == "Second" && request.data()["model"] == "claude-haiku-5-5"
    });
    Ok(())
}

#[laravel::test(app = unconfigured_app)]
async fn the_shared_prop_is_absent_without_a_key(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.ai", Value::Null);

    let response = app
        .post("/admin/-/ai/chat")
        .acting_as(&user)
        .json(json!({ "conversation": null, "message": "Hi" }))
        .await;
    response.assert_status(503);
    assert_eq!(response.json()["code"], "unavailable");
    Ok(())
}

#[laravel::test(app = gated_app)]
async fn a_denying_gate_hides_the_assistant_and_refuses_the_chat(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = provider([text("never")]);

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.ai", Value::Null);

    let response = chat(&app, &user, json!({ "conversation": null, "message": "Hi" })).await;
    response.assert_forbidden();
    assert_eq!(response.json()["code"], "forbidden");
    app.get("/admin/-/ai/conversations")
        .acting_as(&user)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test(app = default_app)]
async fn a_user_is_required(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/admin/-/ai/chat")
        .json(json!({ "conversation": null, "message": "Hi" }))
        .await;
    response.assert_forbidden();
    Ok(())
}

#[laravel::test(app = default_app)]
async fn a_text_turn_streams_and_is_stored(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = provider([text("Hello there")]);

    let response = chat(
        &app,
        &user,
        json!({
            "conversation": null,
            "message": "  Hi\n   there   friend ",
            "context": { "url": "/admin/posts", "title": "Posts", "resource": "posts", "resourceLabel": "Posts", "search": "rust" },
        }),
    )
    .await;
    response.assert_ok();
    let events = events(&response);

    assert_eq!(names(&events), ["start", "text", "done"]);
    assert_eq!(find(&events, "start")["conversation"]["title"], "Hi there friend");
    assert_eq!(find(&events, "text")["delta"], "Hello there");
    assert_eq!(stop(&events), "end");

    http.assert_sent(|request| {
        let first = request.data()["messages"][0]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let system = request.data()["system"].to_string();
        first.starts_with("Hi\n   there   friend\n\n<page_context>")
            && first.contains("<page_context>")
            && first.contains("URL: /admin/posts")
            && first.contains("Resource: Posts (posts)")
            && first.contains("Search: rust")
            && system.contains("Assistant")
            && !system.contains("page_context")
            && !system.contains("/admin/posts\\n")
    });

    let id = find(&events, "start")["conversation"]["id"].as_str().unwrap();
    let shown = app
        .get(format!("/admin/-/ai/conversations/{id}"))
        .acting_as(&user)
        .await;
    shown.assert_ok();
    let shown = shown.json();
    assert_eq!(
        shown["messages"][0],
        json!({ "role": "user", "text": "Hi\n   there   friend" })
    );
    assert_eq!(shown["messages"][1]["role"], "assistant");
    assert_eq!(shown["messages"][1]["text"], "Hello there");
    assert_eq!(shown["stop"], "end");
    Ok(())
}

#[laravel::test(app = default_app)]
async fn a_read_tool_runs_on_the_next_request_and_its_result_goes_to_the_model(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(Post { title: "Alpha" }).await?;
    let http = provider([
        tool("t1", "list_records", json!({ "resource": "posts" })),
        text("You have one post."),
    ]);

    let (id, first) = say(&app, &user, "List my posts").await;
    assert_eq!(names(&first), ["start", "call", "done"]);
    let call = find(&first, "call");
    assert_eq!(call["id"], "t1");
    assert_eq!(call["name"], "list_records");
    assert_eq!(call["effect"], "read");
    assert_eq!(call["needsApproval"], false);
    assert_eq!(call["subject"], "Posts");
    assert_eq!(stop(&first), "tools");

    let second = go_on(&app, &user, &id, json!({})).await;
    assert_eq!(names(&second), ["start", "tool", "text", "done"]);
    let tool = find(&second, "tool");
    assert_eq!(tool["id"], "t1");
    assert_eq!(tool["status"], "done");
    assert_eq!(tool["summary"], "1 record");
    assert_eq!(tool["wrote"], false);
    assert!(tool["preview"].as_str().unwrap().contains("Alpha"));
    assert_eq!(stop(&second), "end");

    http.assert_sent(|request| {
        let messages = &request.data()["messages"];
        messages.as_array().is_some_and(|messages| messages.len() == 3)
            && messages[2]["content"][0]["type"] == "tool_result"
            && messages[2]["content"][0]["tool_use_id"] == "t1"
            && messages[2]["content"][0]["content"]
                .as_str()
                .is_some_and(|content| content.contains("Alpha"))
    });

    let shown = app
        .get(format!("/admin/-/ai/conversations/{id}"))
        .acting_as(&user)
        .await
        .json();
    assert_eq!(shown["messages"][1]["calls"][0]["status"], "done");
    assert_eq!(shown["messages"][1]["calls"][0]["summary"], "1 record");
    assert_eq!(shown["messages"].as_array().unwrap().len(), 3);
    assert_eq!(shown["stop"], "end");
    Ok(())
}

#[laravel::test(app = default_app)]
async fn a_write_waits_for_approval_and_runs_on_approve(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let post = create!(Post { title: "Before" }).await?;
    let http = provider([
        tool(
            "w1",
            "update_record",
            json!({ "resource": "posts", "key": post.id, "data": { "title": "After" } }),
        ),
        text("Updated it."),
    ]);

    let (id, first) = say(&app, &user, "Rename the post").await;
    let call = find(&first, "call");
    assert_eq!(call["effect"], "write");
    assert_eq!(call["needsApproval"], true);
    assert_eq!(stop(&first), "approval");

    let shown = app
        .get(format!("/admin/-/ai/conversations/{id}"))
        .acting_as(&user)
        .await
        .json();
    assert_eq!(shown["stop"], "approval");
    assert_eq!(shown["messages"][1]["calls"][0]["status"], "pending");

    let waiting = go_on(&app, &user, &id, json!({ "decisions": {} })).await;
    assert_eq!(names(&waiting), ["start", "done"]);
    assert_eq!(stop(&waiting), "approval");
    http.assert_sent_count(1);
    assert_eq!(Post::find(post.id).await?.unwrap().title, "Before");

    let approved = go_on(&app, &user, &id, json!({ "decisions": { "w1": "approve" } })).await;
    assert_eq!(names(&approved), ["start", "tool", "text", "done"]);
    let tool = find(&approved, "tool");
    assert_eq!(tool["status"], "done");
    assert_eq!(tool["summary"], "Updated");
    assert_eq!(tool["wrote"], true);
    assert_eq!(Post::find(post.id).await?.unwrap().title, "After");

    let entries = ActivityEntry::query().get().await?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].source, "ai");
    assert_eq!(entries[0].resource, "posts");
    assert_eq!(entries[0].operation, "update");
    assert_eq!(entries[0].actor_id.as_deref(), Some(user.id.to_string().as_str()));

    http.assert_sent(|request| request.data()["messages"][2]["content"][0]["is_error"] == false);
    Ok(())
}

#[laravel::test(app = default_app)]
async fn a_rejected_write_is_declined_and_the_model_hears_about_it(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let post = create!(Post { title: "Before" }).await?;
    let http = provider([
        tool(
            "w1",
            "update_record",
            json!({ "resource": "posts", "key": post.id, "data": { "title": "After" } }),
        ),
        text("Okay, I left it."),
    ]);

    let (id, _) = say(&app, &user, "Rename the post").await;
    let rejected = go_on(&app, &user, &id, json!({ "decisions": { "w1": "reject" } })).await;

    assert_eq!(find(&rejected, "tool")["status"], "declined");
    assert_eq!(find(&rejected, "tool")["wrote"], false);
    assert_eq!(Post::find(post.id).await?.unwrap().title, "Before");
    assert_eq!(ActivityEntry::query().count().await?, 0);
    http.assert_sent(|request| {
        request.data()["messages"][2]["content"][0]["is_error"] == true
            && request.data()["messages"][2]["content"][0]["content"]
                .as_str()
                .is_some_and(|content| content.contains("declined"))
    });
    Ok(())
}

#[laravel::test(app = default_app)]
async fn a_tampered_request_cannot_run_a_write(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let post = create!(Post { title: "Before" }).await?;
    let http = provider([tool(
        "w1",
        "update_record",
        json!({ "resource": "posts", "key": post.id, "data": { "title": "After" } }),
    )]);

    let (id, _) = say(&app, &user, "Rename the post").await;

    for decisions in [json!({}), json!({ "not-mine": "approve" }), json!({ "w1": "maybe" })] {
        let response = chat(&app, &user, json!({ "conversation": id, "decisions": decisions })).await;
        if response.status() == 200 {
            assert_eq!(stop(&events(&response)), "approval");
        } else {
            response.assert_unprocessable();
        }
    }

    assert_eq!(Post::find(post.id).await?.unwrap().title, "Before");
    assert_eq!(ActivityEntry::query().count().await?, 0);
    http.assert_sent_count(1);
    Ok(())
}

#[laravel::test(app = default_app)]
async fn a_new_message_declines_pending_calls(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let post = create!(Post { title: "Before" }).await?;
    let http = provider([
        tool(
            "w1",
            "update_record",
            json!({ "resource": "posts", "key": post.id, "data": { "title": "After" } }),
        ),
        text("Sure, never mind."),
    ]);

    let (id, _) = say(&app, &user, "Rename the post").await;
    let moved_on = go_on(
        &app,
        &user,
        &id,
        json!({ "message": "Never mind", "decisions": { "w1": "approve" } }),
    )
    .await;

    assert_eq!(names(&moved_on), ["start", "tool", "text", "done"]);
    assert_eq!(find(&moved_on, "tool")["status"], "declined");
    assert_eq!(Post::find(post.id).await?.unwrap().title, "Before");
    http.assert_sent(|request| {
        let messages = &request.data()["messages"];
        messages[2]["content"][0]["is_error"] == true
            && messages[2]["content"][1]["text"]
                .as_str()
                .or(messages[3]["content"].as_str())
                .is_some_and(|text| text.starts_with("Never mind"))
    });
    Ok(())
}

#[laravel::test(app = destructive_app)]
async fn confirm_destructive_runs_plain_writes_without_asking(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let post = create!(Post { title: "Before" }).await?;
    let _http = provider([
        tool(
            "w1",
            "update_record",
            json!({ "resource": "posts", "key": post.id, "data": { "title": "After" } }),
        ),
        text("Done."),
    ]);

    let (id, first) = say(&app, &user, "Rename the post").await;
    assert_eq!(find(&first, "call")["needsApproval"], false);
    assert_eq!(stop(&first), "tools");
    let second = go_on(&app, &user, &id, json!({})).await;
    assert_eq!(find(&second, "tool")["wrote"], true);
    assert_eq!(Post::find(post.id).await?.unwrap().title, "After");
    Ok(())
}

#[laravel::test(app = read_only_app)]
async fn read_only_offers_no_write_tools(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = provider([text("Hi")]);

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.ai.readOnly", true);
    say(&app, &user, "Hi").await;

    http.assert_sent(|request| {
        let data = request.data();
        let tools: Vec<&str> = data["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        tools.contains(&"list_records")
            && tools.contains(&"show_records")
            && !tools.contains(&"create_record")
            && !tools.contains(&"update_record")
    });
    Ok(())
}

#[laravel::test(app = default_app)]
async fn the_assistant_works_without_the_mcp_server(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = provider([text("Hi")]);
    say(&app, &user, "Hi").await;

    http.assert_sent(|request| {
        let tools = request.data()["tools"].to_string();
        tools.contains("list_records") && tools.contains("update_record") && !tools.contains("\"tenant\"")
    });
    app.post("/admin/mcp").json(json!({})).await.assert_not_found();
    Ok(())
}

#[laravel::test(app = default_app)]
async fn another_user_cannot_read_or_continue_a_conversation(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let _http = provider([text("Hi"), text("Again")]);
    let (id, _) = say(&app, &owner, "Private").await;

    app.get(format!("/admin/-/ai/conversations/{id}"))
        .acting_as(&other)
        .await
        .assert_not_found();
    chat(&app, &other, json!({ "conversation": id, "message": "Hello" }))
        .await
        .assert_not_found();
    app.delete(format!("/admin/-/ai/conversations/{id}"))
        .acting_as(&other)
        .await
        .assert_not_found();
    let listed = app.get("/admin/-/ai/conversations").acting_as(&other).await.json();
    assert_eq!(listed["conversations"], json!([]));

    app.get(format!("/admin/-/ai/conversations/{id}"))
        .acting_as(&owner)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test(app = two_steps_app)]
async fn the_step_cap_stops_the_loop_until_the_user_resumes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = provider([
        tool("a", "list_resources", json!({})),
        tool("b", "list_resources", json!({})),
        text("Finished."),
    ]);

    let (id, first) = say(&app, &user, "Explore").await;
    assert_eq!(stop(&first), "tools");
    let second = go_on(&app, &user, &id, json!({})).await;
    assert_eq!(stop(&second), "tools");
    http.assert_sent_count(2);

    let limited = go_on(&app, &user, &id, json!({})).await;
    assert_eq!(names(&limited), ["start", "tool", "done"]);
    assert_eq!(stop(&limited), "limit");
    http.assert_sent_count(2);

    let again = go_on(&app, &user, &id, json!({})).await;
    assert_eq!(stop(&again), "limit");
    http.assert_sent_count(2);

    let resumed = go_on(&app, &user, &id, json!({ "resume": true })).await;
    assert_eq!(names(&resumed), ["start", "text", "done"]);
    assert_eq!(stop(&resumed), "end");
    http.assert_sent_count(3);

    let idle = go_on(&app, &user, &id, json!({})).await;
    assert_eq!(names(&idle), ["start", "done"]);
    assert_eq!(stop(&idle), "end");
    http.assert_sent_count(3);
    Ok(())
}

#[laravel::test(app = rate_limited_app)]
async fn messages_are_rate_limited_per_user(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let _http = provider([text("One"), text("Two"), text("Three")]);

    chat(&app, &user, json!({ "conversation": null, "message": "First" }))
        .await
        .assert_ok();
    let limited = chat(&app, &user, json!({ "conversation": null, "message": "Second" })).await;
    limited.assert_status(429);
    assert_eq!(limited.json()["code"], "rate_limited");

    chat(&app, &other, json!({ "conversation": null, "message": "Mine" }))
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test(app = default_app)]
async fn a_provider_failure_on_a_new_conversation_stores_nothing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = provider([failing(), text("Hello")]);
    let body = json!({ "conversation": null, "message": "Hi" });

    let failed = chat(&app, &user, body.clone()).await;
    failed.assert_status(502);
    assert_eq!(failed.json()["code"], "provider_unavailable");
    assert!(failed.json()["message"].is_string());
    let listed = app.get("/admin/-/ai/conversations").acting_as(&user).await.json();
    assert_eq!(listed["conversations"], json!([]));

    let retried = chat(&app, &user, body).await;
    retried.assert_ok();
    let listed = app.get("/admin/-/ai/conversations").acting_as(&user).await.json();
    assert_eq!(listed["conversations"].as_array().unwrap().len(), 1);
    Ok(())
}

#[laravel::test(app = default_app)]
async fn a_retry_after_a_provider_failure_stores_the_message_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = provider([text("First answer"), failing(), text("Second answer")]);
    let (id, _) = say(&app, &user, "One").await;
    let body = json!({ "conversation": id, "message": "Two" });

    chat(&app, &user, body.clone()).await.assert_status(502);
    let shown = app
        .get(format!("/admin/-/ai/conversations/{id}"))
        .acting_as(&user)
        .await
        .json();
    assert_eq!(shown["messages"].as_array().unwrap().len(), 2);

    chat(&app, &user, body).await.assert_ok();
    let shown = app
        .get(format!("/admin/-/ai/conversations/{id}"))
        .acting_as(&user)
        .await
        .json();
    let roles: Vec<&str> = shown["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["user", "assistant", "user", "assistant"]);
    assert_eq!(shown["messages"][2]["text"], "Two");
    Ok(())
}

#[laravel::test(app = default_app)]
async fn tool_results_survive_a_provider_failure_and_are_not_rerun(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let post = create!(Post { title: "Before" }).await?;
    let http = provider([
        tool(
            "w1",
            "update_record",
            json!({ "resource": "posts", "key": post.id, "data": { "title": "After" } }),
        ),
        failing(),
        text("All done."),
    ]);
    let (id, _) = say(&app, &user, "Rename the post").await;
    let approve = json!({ "conversation": id, "decisions": { "w1": "approve" } });

    chat(&app, &user, approve.clone()).await.assert_status(502);
    assert_eq!(Post::find(post.id).await?.unwrap().title, "After");
    assert_eq!(ActivityEntry::query().count().await?, 1);

    let retried = go_on(&app, &user, &id, json!({})).await;
    assert_eq!(names(&retried), ["start", "text", "done"]);
    assert_eq!(stop(&retried), "end");
    assert_eq!(ActivityEntry::query().count().await?, 1);
    http.assert_sent_count(3);
    http.assert_sent(|request| {
        request.data()["messages"][2]["content"][0]["tool_use_id"] == "w1"
            && request.data()["messages"].as_array().unwrap().len() == 3
            && request.data()["messages"][2]["content"][0]["is_error"] == false
    });
    Ok(())
}

#[laravel::test(app = default_app)]
async fn conversations_are_listed_shown_and_deleted(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _http = provider([text("A"), text("B")]);
    let (first, _) = say(&app, &user, "First topic").await;
    let (second, _) = say(&app, &user, "Second topic").await;

    let listed = app.get("/admin/-/ai/conversations").acting_as(&user).await.json();
    let titles: Vec<&str> = listed["conversations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|conversation| conversation["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Second topic", "First topic"]);
    assert!(listed["conversations"][0]["updatedAt"].as_str().unwrap().contains('T'));
    assert_eq!(listed["conversations"][0]["id"], second);

    app.delete(format!("/admin/-/ai/conversations/{first}"))
        .acting_as(&user)
        .await
        .assert_status(204);
    app.get(format!("/admin/-/ai/conversations/{first}"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get("/admin/-/ai/conversations/not-a-uuid")
        .acting_as(&user)
        .await
        .assert_not_found();
    let listed = app.get("/admin/-/ai/conversations").acting_as(&user).await.json();
    assert_eq!(listed["conversations"].as_array().unwrap().len(), 1);
    Ok(())
}

#[laravel::test(app = default_app)]
async fn bad_bodies_are_unprocessable(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    chat(&app, &user, json!({ "conversation": null }))
        .await
        .assert_unprocessable();
    chat(&app, &user, json!({ "conversation": null, "message": "   " }))
        .await
        .assert_unprocessable();
    chat(&app, &user, json!({ "conversation": "nope", "message": "Hi" }))
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = default_app)]
async fn show_records_emits_a_view_and_the_records_endpoint_serves_it(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(Post { title: "Alpha post" }).await?;
    create!(Post { title: "Beta post" }).await?;
    let _http = provider([
        tool(
            "s1",
            "show_records",
            json!({ "resource": "posts", "search": "Alpha", "title": "Matching posts" }),
        ),
        text("Here they are."),
    ]);

    let (id, first) = say(&app, &user, "Show me the alpha posts").await;
    assert_eq!(find(&first, "call")["effect"], "read");
    assert_eq!(find(&first, "call")["needsApproval"], false);

    let second = go_on(&app, &user, &id, json!({})).await;
    let tool = find(&second, "tool");
    assert_eq!(tool["status"], "done");
    assert_eq!(
        tool["view"],
        json!({ "kind": "records", "url": "/admin/-/ai/records/posts?search=Alpha", "title": "Matching posts" })
    );

    let page = app.get("/admin/-/ai/records/posts?search=Alpha").acting_as(&user).await;
    page.assert_ok();
    let page = page.json();
    assert_eq!(page["title"], "Posts");
    assert_eq!(page["indexUrl"], "/admin/posts");
    assert!(
        page["columns"]
            .as_array()
            .unwrap()
            .iter()
            .any(|column| column["name"] == "title")
    );
    let rows = page["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["values"]["title"], "Alpha post");
    assert!(rows[0]["url"].as_str().unwrap().ends_with("/edit"));
    assert_eq!(page["pagination"]["mode"], "offset");
    assert_eq!(page["pagination"]["total"], 1);
    assert_eq!(page["pagination"]["hasMore"], false);

    let all = app.get("/admin/-/ai/records/posts").acting_as(&user).await.json();
    assert_eq!(all["rows"].as_array().unwrap().len(), 2);
    Ok(())
}

#[laravel::test(app = default_app)]
async fn the_records_endpoint_respects_authorisation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin/-/ai/records/posts").await.assert_forbidden();
    let missing = app.get("/admin/-/ai/records/nothing").acting_as(&user).await;
    missing.assert_not_found();
    assert!(missing.json()["message"].is_string());
    app.get("/admin/-/ai/records/posts").acting_as(&user).await.assert_ok();
    Ok(())
}

#[laravel::test(app = environment_tenant_app)]
async fn conversations_and_tools_stay_inside_their_tenant(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let acme = create!(Team {
        name: "Acme",
        slug: "acme"
    })
    .await?;
    let globex = create!(Team {
        name: "Globex",
        slug: "globex"
    })
    .await?;
    acme.users().attach(&user).await?;
    globex.users().attach(&user).await?;
    create!(Post {
        title: "Acme post",
        team_id: acme.id
    })
    .await?;
    create!(Post {
        title: "Globex post",
        team_id: globex.id
    })
    .await?;
    let http = provider([
        tool("t1", "list_records", json!({ "resource": "posts", "tenant": "globex" })),
        text("Done."),
    ]);

    app.get("/admin/acme")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("admin.ai.url", "/admin/acme/-/ai");

    let response = app
        .post("/admin/acme/-/ai/chat")
        .acting_as(&user)
        .json(json!({ "conversation": null, "message": "List posts" }))
        .await;
    response.assert_ok();
    let id = find(&events(&response), "start")["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let second = app
        .post("/admin/acme/-/ai/chat")
        .acting_as(&user)
        .json(json!({ "conversation": id }))
        .await;
    let second = events(&second);
    let preview = find(&second, "tool")["preview"].as_str().unwrap();
    assert!(preview.contains("Acme post"));
    assert!(!preview.contains("Globex post"));
    http.assert_sent(|request| request.data()["tools"].to_string().contains("list_records"));
    assert!(!http.sent()[0].data()["tools"].to_string().contains("\"tenant\""));

    let acme_list = app.get("/admin/acme/-/ai/conversations").acting_as(&user).await.json();
    assert_eq!(acme_list["conversations"].as_array().unwrap().len(), 1);
    let globex_list = app
        .get("/admin/globex/-/ai/conversations")
        .acting_as(&user)
        .await
        .json();
    assert_eq!(globex_list["conversations"], json!([]));
    app.get(format!("/admin/globex/-/ai/conversations/{id}"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get(format!("/admin/acme/-/ai/conversations/{id}"))
        .acting_as(&user)
        .await
        .assert_ok();
    Ok(())
}
