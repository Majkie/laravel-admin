use serde_json::{Map, Value, json};

use super::*;
use crate::form::{Hidden, Placeholder, Repeater, Section, Select, TagsInput, TextInput, Toggle};

fn record(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

fn kinds(schema: &Value) -> Vec<(String, String)> {
    schema["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| {
            (
                field["name"].as_str().unwrap().into(),
                field["type"].as_str().unwrap().into(),
            )
        })
        .collect()
}

#[tokio::test]
async fn relation_paths_read_nested_values_and_lists() {
    let infolist = Infolist::make().schema([
        TextEntry::make("title"),
        TextEntry::make("author.name"),
        TextEntry::make("tags.name"),
        TextEntry::make("author.address.city"),
    ]);
    let data = record(json!({
        "title": "Hello",
        "author": { "name": "Ann", "address": null },
        "tags": [{ "name": "rust" }, { "name": "web" }],
    }));

    let resolved = infolist.resolve(&data).await.unwrap();

    assert_eq!(resolved.values["title"], "Hello");
    assert_eq!(resolved.values["author.name"], "Ann");
    assert_eq!(resolved.values["tags.name"], json!(["rust", "web"]));
    assert_eq!(resolved.values["author.address.city"], Value::Null);
}

#[tokio::test]
async fn entries_label_dotted_names_and_carry_their_formatting() {
    let infolist = Infolist::make().columns(2).entry(
        Section::make("Money").field(
            TextEntry::make("author.name")
                .badge()
                .copyable()
                .money_cents("EUR")
                .limit(10)
                .hint("Shown to the team"),
        ),
    );

    let resolved = infolist.resolve(&Map::new()).await.unwrap();
    let field = &resolved.schema["fields"][0];

    assert_eq!(resolved.schema["columns"], 2);
    assert_eq!(field["label"], "Author name");
    assert_eq!(field["helperText"], "Shown to the team");
    assert_eq!(field["props"]["badge"], true);
    assert_eq!(field["props"]["copyable"], true);
    assert_eq!(field["props"]["format"], "money");
    assert_eq!(field["props"]["currency"], "EUR");
    assert_eq!(field["props"]["divideBy"], 100);
    assert_eq!(resolved.schema["layout"][0]["heading"], "Money");
}

#[tokio::test]
async fn every_entry_kind_has_its_own_type() {
    let infolist = Infolist::make().schema([
        TextEntry::make("a").into(),
        IconEntry::make("b").boolean().into(),
        BooleanEntry::make("c").labels("On", "Off").into(),
        ImageEntry::make("d").circular().size(40).into(),
        ColorEntry::make("e").copyable().into(),
        KeyValueEntry::make("f").key_label("Header").into(),
        RepeatableEntry::make("g")
            .schema([TextEntry::make("name")])
            .grid(2)
            .into(),
    ] as [Component; 7]);

    let schema = serde_json::to_value(&infolist.form).unwrap();

    assert_eq!(
        kinds(&schema).into_iter().map(|(_, kind)| kind).collect::<Vec<_>>(),
        [
            "text-entry",
            "icon-entry",
            "boolean-entry",
            "image-entry",
            "color-entry",
            "key-value-entry",
            "repeatable-entry"
        ]
    );
    assert_eq!(schema["fields"][6]["props"]["itemSchema"]["fields"][0]["name"], "name");
    assert_eq!(schema["fields"][6]["props"]["columns"], 2);
}

#[tokio::test]
async fn a_derived_infolist_converts_fields_and_drops_inputs_that_show_nothing() {
    let form = Form::make()
        .field(TextInput::make("title").url())
        .field(Hidden::make("secret"))
        .field(Placeholder::make("note"))
        .field(Toggle::make("featured"))
        .field(TagsInput::make("keywords"))
        .field(
            Section::make("Meta")
                .field(Select::make("status").options([("draft", "Draft"), ("live", "Live")]))
                .field(Hidden::make("also_hidden")),
        );
    let values = record(json!({ "title": "https://x.test", "featured": true, "keywords": ["a"], "status": "live" }));

    let resolved = Infolist::derive(&form, values).await.unwrap();

    assert_eq!(
        kinds(&resolved.schema),
        [
            ("title".into(), "text-entry".into()),
            ("featured".into(), "boolean-entry".into()),
            ("keywords".into(), "text-entry".into()),
            ("status".into(), "text-entry".into()),
        ]
    );
    assert_eq!(resolved.schema["fields"][0]["props"]["url"], true);
    assert_eq!(resolved.schema["fields"][2]["props"]["badge"], true);
    assert_eq!(
        resolved.schema["fields"][3]["props"]["options"],
        json!([{ "value": "live", "label": "Live" }])
    );
    let layout = resolved.schema["layout"].to_string();
    assert!(
        !layout.contains("secret") && !layout.contains("note") && !layout.contains("also_hidden"),
        "{layout}"
    );
    assert!(layout.contains("status") && layout.contains("Meta"));
}

#[tokio::test]
async fn a_derived_repeater_keeps_its_items_and_converts_their_fields() {
    let form = Form::make().field(Repeater::make("links").schema([
        Field::from(TextInput::make("label")),
        Field::from(Toggle::make("external")),
        Field::from(Hidden::make("token")),
    ]));
    let values = record(json!({ "links": [{ "label": "Docs", "external": false, "token": "x" }] }));

    let resolved = Infolist::derive(&form, values).await.unwrap();
    let field = &resolved.schema["fields"][0];

    assert_eq!(field["type"], "repeatable-entry");
    assert_eq!(
        kinds(&field["props"]["itemSchema"]),
        [
            ("label".into(), "text-entry".into()),
            ("external".into(), "boolean-entry".into())
        ]
    );
    assert_eq!(resolved.values["links"][0]["label"], "Docs");
}

#[tokio::test]
async fn an_empty_infolist_is_detected() {
    assert!(Infolist::make().is_empty());
    assert!(!Infolist::make().entry(TextEntry::make("a")).is_empty());
}

#[tokio::test]
async fn html_and_markdown_entries_never_carry_script() {
    let infolist = Infolist::make().schema([
        TextEntry::make("body").html(),
        TextEntry::make("notes").markdown(),
        TextEntry::make("plain"),
    ]);
    let data = record(json!({
        "body": "<p onclick=\"x()\">Hi</p><script>alert(1)</script><a href=\"javascript:alert(2)\">go</a>",
        "notes": "> quoted & kept\n<script>alert(3)</script><img src=x onerror=alert(4)>",
        "plain": "<script>stays text</script>",
    }));

    let resolved = infolist.resolve(&data).await.unwrap();
    let body = resolved.values["body"].as_str().unwrap();
    let notes = resolved.values["notes"].as_str().unwrap();

    assert!(
        !body.contains("script") && !body.contains("onclick") && !body.contains("javascript:"),
        "{body}"
    );
    assert!(body.contains("Hi"));
    assert!(!notes.contains("script") && !notes.contains("onerror"), "{notes}");
    assert!(notes.starts_with("> quoted & kept"), "{notes}");
    assert_eq!(resolved.values["plain"], "<script>stays text</script>");
}
