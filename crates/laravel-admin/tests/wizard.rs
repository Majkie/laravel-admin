use std::sync::Arc;

use laravel::http::{Json, Request};
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel_admin::{Form, FormState, LiveResponse, Section, Select, Step, TextInput, Wizard, field};
use serde_json::{Value, json};

fn form() -> Form {
    Form::make().field(
        Wizard::make([
            Step::make("Account")
                .description("Who is it for?")
                .icon("users")
                .schema([TextInput::make("name").required().max_length(10)]),
            Step::make("Billing")
                .visible_when(field("plan").eq("paid"))
                .schema([TextInput::make("vat").required()]),
            Step::make("Review").field(
                Section::make("Plan").field(
                    Select::make("plan")
                        .required()
                        .options([("free", "Free"), ("paid", "Paid")]),
                ),
            ),
        ])
        .skippable()
        .start_on(2),
    )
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

async fn validate_step(app: &Application, names: &[&str], state: Value) -> Value {
    app.post("/live")
        .header("Accept", "application/json")
        .json(json!({ "state": state, "validate": names }))
        .await
        .json()
}

#[test]
fn a_wizard_is_transparent_to_whatever_walks_the_fields() {
    let schema = serde_json::to_value(form()).unwrap();
    let names: Vec<_> = schema["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["name", "vat", "plan"]);
    assert_eq!(
        schema["fields"][1]["visibleWhen"],
        json!({ "op": "eq", "field": "plan", "value": "paid" })
    );
}

#[test]
fn the_layout_describes_the_steps() {
    let schema = serde_json::to_value(form()).unwrap();
    let wizard = &schema["layout"][0];
    assert_eq!(wizard["type"], "wizard");
    assert_eq!(wizard["skippable"], true);
    assert_eq!(wizard["startOn"], 2);
    let steps = wizard["steps"].as_array().unwrap();
    assert_eq!(
        steps
            .iter()
            .map(|step| step["key"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["account", "billing", "review"]
    );
    assert_eq!(steps[0]["description"], "Who is it for?");
    assert_eq!(steps[0]["icon"], "users");
    assert_eq!(steps[0]["children"][0], json!({ "type": "field", "name": "name" }));
    assert_eq!(steps[1]["visibleWhen"]["field"], "plan");
    assert_eq!(steps[2]["children"][0]["type"], "section");
}

#[test]
fn steps_with_the_same_label_get_distinct_keys() {
    let schema = serde_json::to_value(Form::make().field(Wizard::make([
        Step::make("Details").schema([TextInput::make("a")]),
        Step::make("Details").schema([TextInput::make("b")]),
        Step::make("!!!").schema([TextInput::make("c")]),
    ])))
    .unwrap();
    let keys: Vec<_> = schema["layout"][0]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["key"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(keys, ["details", "details-2", "3"]);
}

#[laravel::test(app = app)]
async fn a_step_validates_only_its_own_fields(app: Application) {
    let answer = validate_step(&app, &["name"], json!({ "name": "", "plan": "free" })).await;
    assert_eq!(answer["validated"], json!(["name"]));
    assert_eq!(
        answer["errors"].as_object().unwrap().keys().collect::<Vec<_>>(),
        ["name"]
    );

    let answer = validate_step(&app, &["name"], json!({ "name": "Ann" })).await;
    assert_eq!(answer["errors"], json!({}));
    assert_eq!(answer["validated"], json!(["name"]));

    let answer = validate_step(&app, &["name"], json!({ "name": "far too long a name" })).await;
    assert!(answer["errors"]["name"].as_str().is_some());
}

#[laravel::test(app = app)]
async fn a_hidden_step_is_skipped_by_the_server(app: Application) {
    let answer = validate_step(&app, &["vat"], json!({ "plan": "free" })).await;
    assert_eq!(answer["errors"], json!({}));

    let answer = validate_step(&app, &["vat"], json!({ "plan": "paid" })).await;
    assert!(answer["errors"]["vat"].as_str().is_some());
}

#[laravel::test(app = app)]
async fn the_final_submit_validates_every_step(app: Application) {
    app.post("/submit")
        .header("Accept", "application/json")
        .json(json!({ "plan": "paid" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["name", "vat"]);

    let answer: Value = app
        .post("/submit")
        .header("Accept", "application/json")
        .json(json!({ "name": "Ann", "plan": "free", "vat": "ignored" }))
        .await
        .json();
    assert_eq!(answer["values"], json!({ "name": "Ann", "plan": "free" }));
    assert_eq!(answer["ignored"], json!(["vat"]));
}
