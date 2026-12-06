use std::sync::Arc;

use laravel::http::{Json, Request};
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel_admin::{Form, FormState, LiveResponse, Select, TextInput, Textarea, field};
use serde_json::{Value, json};

fn slugify(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join("-").to_lowercase()
}

fn form() -> Form {
    Form::make()
        .field(
            TextInput::make("title")
                .required()
                .after_state_updated(|state| async move {
                    let previous = state.old::<String>("title").unwrap_or_default();
                    if state.string("slug") == slugify(&previous) {
                        state.set("slug", slugify(&state.string("title")));
                    }
                    Ok(())
                }),
        )
        .field(TextInput::make("slug").max_length(20))
        .field(Select::make("country").options([("nl", "Netherlands"), ("be", "Belgium")]))
        .field(
            Select::make("city")
                .reacts_to("country")
                .options_using(|state| async move {
                    Ok(match state.string("country").as_str() {
                        "nl" => vec![("ams", "Amsterdam"), ("rtm", "Rotterdam")],
                        "be" => vec![("bru", "Brussels")],
                        _ => Vec::new(),
                    })
                }),
        )
        .field(Select::make("status").options([("draft", "Draft"), ("rejected", "Rejected"), ("locked", "Locked")]))
        .field(
            Textarea::make("reason")
                .max_length(10)
                .visible_when(field("status").eq("rejected"))
                .required_when(field("status").eq("rejected")),
        )
        .field(
            TextInput::make("note")
                .max_length(5)
                .disabled_when(field("status").eq("locked")),
        )
        .field(TextInput::make("secret").visible_using(|state| async move { Ok(state.string("status") != "locked") }))
}

async fn live(request: Request) -> laravel::Result<Json<LiveResponse>> {
    form().state_update(Arc::new(request)).await
}

async fn submit(request: Request) -> laravel::Result<Json<Value>> {
    let request = Arc::new(request);
    let state = FormState::new(Arc::clone(&request), request.parse()?);
    let validated = form().validate_state(&state).await?;
    Ok(Json(
        json!({ "values": validated.values, "ignored": validated.ignored }),
    ))
}

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("SESSION_DRIVER", "memory")])
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.post("/live", live);
                route.post("/submit", submit);
            });
        })
        .create()
}

async fn ask(app: &Application, body: Value) -> Value {
    app.post("/live")
        .header("Accept", "application/json")
        .json(body)
        .await
        .json()
}

#[test]
fn reactive_fields_serialize_their_conditions_and_live_mode() {
    let schema = serde_json::to_value(form()).unwrap();
    let fields = &schema["fields"];
    assert_eq!(fields[0]["live"], json!({ "on": "change", "validate": false }));
    assert_eq!(fields[2]["live"], json!({ "on": "change", "validate": false }));
    assert!(fields[1].get("live").is_none());
    assert_eq!(
        fields[5]["visibleWhen"],
        json!({ "op": "eq", "field": "status", "value": "rejected" })
    );
    assert_eq!(
        fields[5]["requiredWhen"],
        json!({ "op": "eq", "field": "status", "value": "rejected" })
    );
    assert_eq!(fields[5]["required"], false);
    assert_eq!(fields[6]["disabledWhen"]["op"], "eq");
    assert!(fields[7].get("hidden").is_none());
}

#[laravel::test(app = app)]
async fn a_live_request_runs_after_state_updated_with_the_old_value(app: Application) {
    let answer = ask(
        &app,
        json!({
            "state": { "title": "Hello big world", "slug": "hello-big" },
            "previous": { "title": "Hello big" },
            "changed": ["title"],
        }),
    )
    .await;
    assert_eq!(answer["state"], json!({ "slug": "hello-big-world" }));
    assert_eq!(answer["errors"], json!({}));
    assert_eq!(answer["validated"], json!([]));

    let answer = ask(
        &app,
        json!({
            "state": { "title": "Hello big world", "slug": "mine" },
            "previous": { "title": "Hello big" },
            "changed": ["title"],
        }),
    )
    .await;
    assert_eq!(answer["state"], json!({}));
}

#[laravel::test(app = app)]
async fn dependent_options_come_back_and_a_stale_value_is_cleared(app: Application) {
    let answer = ask(
        &app,
        json!({
            "state": { "country": "be", "city": "ams" },
            "previous": { "country": "nl" },
            "changed": ["country"],
        }),
    )
    .await;
    assert_eq!(
        answer["fields"]["city"]["options"],
        json!([{ "value": "bru", "label": "Brussels" }])
    );
    assert_eq!(answer["state"], json!({ "city": null }));
    assert!(answer["fields"].get("title").is_none());

    let answer = ask(
        &app,
        json!({ "state": { "country": "nl", "city": "rtm" }, "changed": ["country"] }),
    )
    .await;
    assert_eq!(answer["state"], json!({}));
    assert_eq!(answer["fields"]["city"]["options"][1]["label"], "Rotterdam");

    let answer = ask(
        &app,
        json!({ "state": { "title": "x" }, "previous": { "title": "" }, "changed": ["title"] }),
    )
    .await;
    assert!(answer["fields"].get("city").is_none());
}

#[laravel::test(app = app)]
async fn server_closures_hide_fields_and_only_the_touched_fields_are_validated(app: Application) {
    let answer = ask(
        &app,
        json!({
            "state": { "status": "locked", "title": "", "slug": "x".repeat(30) },
            "changed": ["status"],
            "validate": ["title", "slug", "note", "nope"],
        }),
    )
    .await;
    assert_eq!(answer["fields"]["secret"], json!({ "hidden": true }));
    assert_eq!(
        answer["errors"],
        json!({
            "title": "The Title field is required.",
            "slug": "The Slug field must not be greater than 20 characters.",
        })
    );
    assert_eq!(answer["validated"], json!(["title", "slug", "note"]));
}

#[laravel::test(app = app)]
async fn a_hidden_field_is_not_validated_and_a_required_when_field_is(app: Application) {
    let response = app
        .post("/submit")
        .header("Accept", "application/json")
        .json(json!({ "title": "Hi", "status": "draft", "reason": "far too long for the limit" }))
        .await;
    response.assert_ok();
    let answer = response.json();
    assert!(answer["values"].get("reason").is_none());
    assert_eq!(answer["ignored"], json!(["reason"]));

    app.post("/submit")
        .header("Accept", "application/json")
        .json(json!({ "title": "Hi", "status": "rejected" }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[("reason", "The Reason field is required.")]);
    let answer = app
        .post("/submit")
        .header("Accept", "application/json")
        .json(json!({ "title": "Hi", "status": "rejected", "reason": "no fit" }))
        .await
        .json();
    assert_eq!(answer["values"]["reason"], "no fit");
    assert_eq!(answer["ignored"], json!([]));
}

#[laravel::test(app = app)]
async fn disabled_and_server_hidden_fields_are_ignored_on_submit(app: Application) {
    let answer = app
        .post("/submit")
        .header("Accept", "application/json")
        .json(json!({ "title": "Hi", "status": "locked", "note": "way too long", "secret": "x" }))
        .await
        .json();
    let ignored = answer["ignored"].as_array().unwrap();
    assert!(ignored.contains(&json!("note")) && ignored.contains(&json!("secret")));
    assert!(answer["values"].get("note").is_none());
}

#[laravel::test(app = app)]
async fn options_using_limits_what_a_select_accepts(app: Application) {
    app.post("/submit")
        .header("Accept", "application/json")
        .json(json!({ "title": "Hi", "country": "be", "city": "ams" }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[("city", "The selected City is invalid.")]);
    app.post("/submit")
        .header("Accept", "application/json")
        .json(json!({ "title": "Hi", "country": "be", "city": "bru" }))
        .await
        .assert_ok();
}
