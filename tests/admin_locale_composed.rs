use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn switch_to(app: &Application, locale: &str) -> TestResponse {
    app.post("/admin/-/locale")
        .from("/admin")
        .json(json!({ "locale": locale }))
        .await
}

fn messages(response: &TestResponse) -> Value {
    let props = serde_json::to_value(&response.assert_inertia().page().props).unwrap();
    props["i18n"]["messages"].clone()
}

#[laravel::test]
async fn composed_labels_come_from_parameterised_entries(app: Application) -> laravel::Result<()> {
    let switched = switch_to(&app, "cs").await;
    let messages = messages(&app.get("/admin/posts").with_cookies_from(&switched).await);

    for key in [
        "resource.new",
        "resource.empty",
        "table.all_of",
        "table.row_label",
        "table.row_fallback",
        "widgets.range_label",
        "column.items",
        "shell.toggle_sidebar",
    ] {
        assert!(messages.get(key).is_some(), "{key} is missing from the Czech catalog");
    }
    assert_eq!(messages["resource.new"], "Nový záznam: {label}");
    assert_eq!(messages["table.all_of"], "Všechny: {label}");

    Ok(())
}

#[test]
fn the_czech_catalog_has_every_english_key() {
    let read = |name: &str| -> std::collections::BTreeSet<String> {
        let path = format!("{}/crates/laravel-admin/lang/{name}.json", env!("CARGO_MANIFEST_DIR"));
        let catalog: serde_json::Map<String, Value> =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        catalog.keys().cloned().collect()
    };
    assert_eq!(read("en"), read("cs"));
}

#[laravel::test]
async fn every_locale_is_named_in_its_own_language(app: Application) -> laravel::Result<()> {
    let switched = switch_to(&app, "ar").await;
    let props = serde_json::to_value(
        &app.get("/admin")
            .with_cookies_from(&switched)
            .await
            .assert_inertia()
            .page()
            .props,
    )
    .unwrap();
    let labels: Vec<_> = props["admin"]["locales"]
        .as_array()
        .unwrap()
        .iter()
        .map(|locale| locale["label"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(labels, ["English", "Čeština", "العربية"]);
    Ok(())
}
