use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel_admin::{
    BadgeColumn, Checkbox, DateColumn, Form, Select, SelectFilter, Table, TextColumn, TextInput, Textarea,
};
use serde_json::{Map, Value, json};

fn form() -> Form {
    Form::make()
        .field(TextInput::make("name").required().min_length(3).max_length(10))
        .field(TextInput::make("email").email().label("Email address"))
        .field(TextInput::make("age").numeric().min_value(18))
        .field(Textarea::make("bio").rows(6))
        .field(Select::make("plan").options([("free", "Free"), ("pro", "Pro")]))
        .field(Select::make("seats").options([(1, "One"), (2, "Two")]))
        .field(Checkbox::make("subscribed"))
}

async fn signup(request: Request) -> laravel::Result<Json<Map<String, Value>>> {
    Ok(Json(form().validate(&request).await?))
}

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("SESSION_DRIVER", "memory")])
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.post("/signup", signup);
            });
        })
}

fn app() -> Application {
    configure().create()
}

#[laravel::test(app = app)]
async fn a_form_validates_a_request_without_a_panel(app: Application) {
    let response = app
        .post("/signup")
        .header("Accept", "application/json")
        .json(json!({
            "name": "Ann", "email": "ann@example.com", "age": 30, "plan": "pro", "seats": 2,
            "subscribed": true, "ignored": "x",
        }))
        .await;

    response.assert_ok();
    assert_eq!(
        response.json(),
        json!({
            "name": "Ann", "email": "ann@example.com", "age": 30, "bio": null, "plan": "pro", "seats": 2,
            "subscribed": true,
        })
    );
}

#[laravel::test(app = app)]
async fn field_rules_report_labelled_errors(app: Application) {
    app.post("/signup")
        .header("Accept", "application/json")
        .json(json!({ "name": "A", "email": "nope", "age": "abc", "plan": "gold", "seats": 3 }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[
            ("name", "The Name field must be at least 3 characters."),
            ("email", "The Email address field must be a valid email address."),
            ("age", "The Age field must be a number."),
            ("plan", "The selected Plan is invalid."),
            ("seats", "The selected Seats is invalid."),
        ]);

    app.post("/signup")
        .header("Accept", "application/json")
        .json(json!({ "name": "Ann", "age": 17 }))
        .await
        .assert_invalid(&["age"]);
}

#[test]
fn fields_serialize_for_the_frontend() {
    let form = form();
    assert_eq!(
        serde_json::to_value(&form.fields[0]).unwrap(),
        json!({
            "type": "text", "name": "name", "label": "Name", "required": true,
            "placeholder": null, "helperText": null,
            "props": { "inputType": "text", "maxLength": 10 },
        })
    );
    assert_eq!(
        serde_json::to_value(&form.fields[3]).unwrap()["props"],
        json!({ "rows": 6 })
    );
    assert_eq!(
        serde_json::to_value(&form.fields[5]).unwrap()["props"]["options"],
        json!([{ "value": 1, "label": "One" }, { "value": 2, "label": "Two" }])
    );
    assert_eq!(serde_json::to_value(&form.fields[6]).unwrap()["props"], json!({}));
}

#[test]
fn values_picks_the_form_fields_from_a_record() {
    let record = json!({ "name": "Ann", "id": 1, "plan": "pro" });
    let values = form().values(record.as_object().unwrap());
    assert_eq!(values["name"], "Ann");
    assert_eq!(values["email"], Value::Null);
    assert!(!values.contains_key("id"));
}

#[test]
fn columns_and_filters_serialize_for_the_frontend() {
    let table = Table::make()
        .column(TextColumn::make("title").sortable().searchable())
        .column(BadgeColumn::make("status").colors([("draft", "gray")]))
        .column(DateColumn::make("created_at").date_time())
        .filter(SelectFilter::make("status").options([("draft", "Draft")]));

    assert_eq!(
        serde_json::to_value(&table.columns).unwrap(),
        json!([
            { "type": "text", "name": "title", "label": "Title", "sortable": true, "props": {} },
            { "type": "badge", "name": "status", "label": "Status", "sortable": false, "props": { "colors": { "draft": "gray" } } },
            { "type": "date", "name": "created_at", "label": "Created at", "sortable": false, "props": { "format": "datetime" } },
        ])
    );
    assert_eq!(table.filters[0].options[0].label, "Draft");
}
