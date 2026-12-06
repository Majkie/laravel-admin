use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel_admin::{
    CheckboxList, ColorPicker, DatePicker, DateTimePicker, Fieldset, Form, Grid, Hidden, KeyValue, NumberInput,
    Placeholder, Radio, Repeater, Section, Tab, Tabs, TagsInput, TextInput, TimePicker, Toggle, ToggleButtons, field,
};
use serde_json::{Map, Value, json};

fn form() -> Form {
    Form::make()
        .field(Toggle::make("active").on_label("On"))
        .field(
            Radio::make("plan")
                .options([("free", "Free"), ("pro", "Pro")])
                .required(),
        )
        .field(CheckboxList::make("channels").options([("mail", "Mail"), ("sms", "SMS")]))
        .field(ToggleButtons::make("size").options([(1, "S"), (2, "M")]))
        .field(TextInput::make("site").url())
        .field(TextInput::make("phone").tel())
        .field(TextInput::make("password").password().min_length(8))
        .field(NumberInput::make("qty").min(1).max(10).step(1))
        .field(NumberInput::make("count").integer())
        .field(DatePicker::make("starts_on").min("2026-01-01").max("2026-12-31"))
        .field(DateTimePicker::make("starts_at"))
        .field(TimePicker::make("opens"))
        .field(ColorPicker::make("color"))
        .field(TagsInput::make("tags").max_tags(3).tag_max_length(5))
        .field(KeyValue::make("meta"))
        .field(
            Repeater::make("items")
                .schema([
                    TextInput::make("name").required().max_length(5),
                    TextInput::make("note"),
                ])
                .max_items(3),
        )
        .field(Hidden::make("token"))
        .field(Placeholder::make("hint").content("Read only"))
}

async fn save(request: Request) -> laravel::Result<Json<Map<String, Value>>> {
    Ok(Json(form().validate(&request).await?))
}

fn app() -> Application {
    let configure: ApplicationBuilder = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("SESSION_DRIVER", "memory")])
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.post("/save", save);
            });
        });
    configure.create()
}

fn valid() -> Value {
    json!({
        "active": true, "plan": "pro", "channels": ["sms"], "size": 2, "site": "https://example.com",
        "phone": "+31 20 123", "password": "longenough", "qty": 3, "count": 4, "starts_on": "2026-06-01",
        "starts_at": "2026-06-01T10:30:00Z", "opens": "09:30", "color": "#1e90ff", "tags": ["a", "b"],
        "meta": { "k": "v" }, "items": [{ "name": "one", "note": "x" }], "token": "abc", "hint": "ignored",
    })
}

#[laravel::test(app = app)]
async fn every_field_accepts_a_valid_value(app: Application) {
    let response = app
        .post("/save")
        .header("Accept", "application/json")
        .json(valid())
        .await;
    response.assert_ok();
    let saved = response.json();
    assert_eq!(saved["active"], true);
    assert_eq!(saved["channels"], json!(["sms"]));
    assert_eq!(saved["tags"], json!(["a", "b"]));
    assert_eq!(saved["meta"], json!({ "k": "v" }));
    assert_eq!(saved["items"], json!([{ "name": "one", "note": "x" }]));
    assert!(saved.get("hint").is_none(), "a placeholder holds no value");
}

#[laravel::test(app = app)]
async fn invalid_values_are_reported_by_field(app: Application) {
    let mut input = valid();
    input["plan"] = json!("gold");
    input["channels"] = json!(["fax"]);
    input["size"] = json!(3);
    input["site"] = json!("not a url");
    input["password"] = json!("short");
    input["qty"] = json!(11);
    input["count"] = json!(1.5);
    input["starts_on"] = json!("2027-01-01");
    input["starts_at"] = json!("yesterday");
    input["opens"] = json!("25:99");
    input["color"] = json!("blue");
    input["tags"] = json!(["a", "b", "c", "d"]);
    app.post("/save")
        .header("Accept", "application/json")
        .json(input)
        .await
        .assert_status(422)
        .assert_invalid(&[
            "plan",
            "channels.0",
            "size",
            "site",
            "password",
            "qty",
            "count",
            "starts_on",
            "starts_at",
            "opens",
            "color",
            "tags",
        ]);
}

#[laravel::test(app = app)]
async fn tags_are_short_text(app: Application) {
    let mut input = valid();
    input["tags"] = json!(["toolongtag"]);
    app.post("/save")
        .header("Accept", "application/json")
        .json(input)
        .await
        .assert_invalid(&["tags.0"]);
}

#[laravel::test(app = app)]
async fn repeater_errors_name_the_item_and_the_field(app: Application) {
    let mut input = valid();
    input["items"] = json!([{ "name": "ok" }, { "name": "" }, { "name": "waytoolong" }]);
    app.post("/save")
        .header("Accept", "application/json")
        .json(input)
        .await
        .assert_status(422)
        .assert_invalid(&["items.1.name", "items.2.name"]);

    let mut input = valid();
    input["items"] = json!([{ "name": "a" }, { "name": "b" }, { "name": "c" }, { "name": "d" }]);
    app.post("/save")
        .header("Accept", "application/json")
        .json(input)
        .await
        .assert_invalid(&["items"]);
}

#[laravel::test(app = app)]
async fn a_blank_password_is_dropped_and_a_secret_is_never_a_value(app: Application) {
    let mut input = valid();
    input["password"] = json!("");
    let response = app.post("/save").header("Accept", "application/json").json(input).await;
    response.assert_ok();
    assert!(response.json().get("password").is_none_or(Value::is_null));

    let form = form();
    let record = json!({ "password": "stored-hash", "site": "https://example.com" });
    let values = form.values(record.as_object().unwrap());
    assert!(values.get("password").is_none(), "a password is never sent back");
    assert_eq!(values["site"], "https://example.com");
}

#[test]
fn fields_serialize_their_kind_and_props() {
    let form = form();
    let field =
        |name: &str| serde_json::to_value(form.fields.iter().find(|field| field.name == name).unwrap()).unwrap();
    assert_eq!(field("active")["type"], "toggle");
    assert_eq!(field("active")["default"], false);
    assert_eq!(field("active")["props"]["onLabel"], "On");
    assert_eq!(field("plan")["type"], "radio");
    assert_eq!(
        field("plan")["props"]["options"][1],
        json!({ "value": "pro", "label": "Pro" })
    );
    assert_eq!(field("channels")["type"], "checkbox-list");
    assert_eq!(field("channels")["props"]["multiple"], true);
    assert_eq!(field("password")["props"]["inputType"], "password");
    assert_eq!(field("password")["props"]["secret"], true);
    assert_eq!(field("site")["props"]["inputType"], "url");
    assert_eq!(field("qty")["type"], "number");
    assert_eq!(field("qty")["props"], json!({ "min": 1.0, "max": 10.0, "step": 1.0 }));
    assert_eq!(field("starts_on")["type"], "date");
    assert_eq!(field("starts_on")["props"]["min"], "2026-01-01");
    assert_eq!(field("starts_at")["type"], "datetime");
    assert_eq!(field("opens")["type"], "time");
    assert_eq!(field("color")["type"], "color");
    assert_eq!(field("tags")["type"], "tags");
    assert_eq!(field("tags")["props"]["maxTags"], 3);
    assert_eq!(field("meta")["type"], "key-value");
    assert_eq!(field("items")["type"], "repeater");
    assert_eq!(field("items")["schema"]["fields"][0]["name"], "name");
    assert_eq!(field("items")["props"]["maxItems"], 3);
    assert_eq!(field("hint")["type"], "placeholder");
    assert_eq!(field("hint")["props"]["content"], "Read only");
}

#[test]
fn layout_components_flatten_into_the_fields_and_keep_the_tree() {
    let form = Form::make()
        .columns(3)
        .field(
            Section::make("Content")
                .description("What readers see")
                .column_span(2)
                .field(TextInput::make("title").column_span_full())
                .field(Grid::make(2).field(TextInput::make("a")).field(TextInput::make("b"))),
        )
        .field(Fieldset::make("Meta").field(TextInput::make("c")))
        .field(
            Tabs::make()
                .tab(Tab::make("One").columns(2).schema([TextInput::make("d")]))
                .tab(Tab::make("Two").schema([TextInput::make("e")])),
        )
        .field(TextInput::make("loose"));

    let names: Vec<&str> = form.fields.iter().map(|field| field.name.as_str()).collect();
    assert_eq!(names, ["title", "a", "b", "c", "d", "e", "loose"]);

    let schema = serde_json::to_value(&form).unwrap();
    assert_eq!(schema["columns"], 3);
    let layout = &schema["layout"];
    assert_eq!(layout[0]["type"], "section");
    assert_eq!(layout[0]["heading"], "Content");
    assert_eq!(layout[0]["columnSpan"], 2);
    assert_eq!(layout[0]["children"][0], json!({ "type": "field", "name": "title" }));
    assert_eq!(layout[0]["children"][1]["type"], "grid");
    assert_eq!(layout[0]["children"][1]["columns"], 2);
    assert_eq!(layout[1]["type"], "fieldset");
    assert_eq!(layout[2]["type"], "tabs");
    assert_eq!(layout[2]["tabs"][0]["label"], "One");
    assert_eq!(layout[2]["tabs"][0]["columns"], 2);
    assert_eq!(layout[2]["tabs"][1]["children"][0]["name"], "e");
    assert_eq!(layout[3], json!({ "type": "field", "name": "loose" }));
    assert_eq!(serde_json::to_value(&form.fields[0]).unwrap()["columnSpan"], "full");
}

#[test]
fn a_layout_condition_applies_to_every_field_inside_it() {
    let form = Form::make().field(Toggle::make("featured")).field(
        Section::make("Spotlight")
            .visible_when(field("featured").is_true())
            .field(TextInput::make("reason").visible_when(field("reason_needed").is_true()))
            .field(
                Fieldset::make("Deep")
                    .visible_when(field("status").eq("live"))
                    .field(TextInput::make("deep")),
            ),
    );
    let condition = |name: &str| {
        serde_json::to_value(form.fields.iter().find(|field| field.name == name).unwrap()).unwrap()["visibleWhen"]
            .clone()
    };
    assert_eq!(condition("featured"), Value::Null);
    let reason = condition("reason").to_string();
    assert!(
        reason.contains("reason_needed") && reason.contains("featured"),
        "{reason}"
    );
    let deep = condition("deep").to_string();
    assert!(deep.contains("featured") && deep.contains("status"), "{deep}");
}
