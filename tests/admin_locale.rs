use app::models::Post;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn switch_to(app: &Application, locale: &str) -> TestResponse {
    app.post("/admin/-/locale")
        .from("/admin")
        .json(json!({ "locale": locale }))
        .await
}

fn props(response: &TestResponse) -> Value {
    serde_json::to_value(&response.assert_inertia().page().props).unwrap()
}

#[laravel::test]
async fn the_panel_starts_in_its_default_locale(app: Application) -> laravel::Result<()> {
    let page = props(&app.get("/admin").await);

    assert_eq!(page["admin"]["locale"], "en");
    assert_eq!(page["admin"]["dir"], "ltr");
    assert_eq!(
        page["admin"]["locales"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["code"].clone())
            .collect::<Vec<_>>(),
        vec![json!("en"), json!("cs"), json!("ar")]
    );
    assert_eq!(page["admin"]["localeUrl"], "/admin/-/locale");

    Ok(())
}

#[laravel::test]
async fn switching_the_locale_is_remembered_in_a_cookie(app: Application) -> laravel::Result<()> {
    let switched = switch_to(&app, "cs").await;
    switched.assert_redirect_back();

    let page = props(&app.get("/admin").with_cookies_from(&switched).await);
    assert_eq!(page["admin"]["locale"], "cs");
    assert_eq!(page["title"], "Nástěnka");

    Ok(())
}

#[laravel::test]
async fn an_unknown_locale_is_refused(app: Application) -> laravel::Result<()> {
    switch_to(&app, "xx").await.assert_status(422);

    Ok(())
}

#[laravel::test]
async fn right_to_left_locales_set_the_direction(app: Application) -> laravel::Result<()> {
    let switched = switch_to(&app, "ar").await;

    let page = props(&app.get("/admin").with_cookies_from(&switched).await);
    assert_eq!(page["admin"]["locale"], "ar");
    assert_eq!(page["admin"]["dir"], "rtl");

    Ok(())
}

#[laravel::test]
async fn resource_and_field_labels_are_translated(app: Application) -> laravel::Result<()> {
    create!(Post { title: "Hello" }).await?;
    let switched = switch_to(&app, "cs").await;

    let page = props(&app.get("/admin/posts").with_cookies_from(&switched).await);
    assert_eq!(page["resource"]["pluralLabel"], "Články");
    assert_eq!(page["title"], "Články");
    let columns = serde_json::to_string(&page["table"]["columns"]).unwrap();
    assert!(columns.contains("Název"), "{}", &columns[..columns.len().min(700)]);

    Ok(())
}

#[laravel::test]
async fn built_in_texts_are_translated_and_the_browser_gets_only_the_active_catalog(
    app: Application,
) -> laravel::Result<()> {
    let switched = switch_to(&app, "cs").await;

    let page = props(&app.get("/admin/posts/create").with_cookies_from(&switched).await);
    let messages = &page["i18n"]["messages"];
    assert_eq!(messages["common.save"], "Uložit");
    assert!(messages.get("server.anything").is_none());
    assert_eq!(page["i18n"]["locale"], "cs");

    Ok(())
}

#[laravel::test]
async fn missing_keys_fall_back_to_english(app: Application) -> laravel::Result<()> {
    let switched = switch_to(&app, "ar").await;

    let page = props(&app.get("/admin").with_cookies_from(&switched).await);
    let messages = &page["i18n"]["messages"];
    assert_eq!(messages["common.save"], "حفظ");
    assert_eq!(
        messages["table.reorder_help"],
        "Drag the handle to move a row, or press Space to pick it up, use the arrow keys to move it, and press Space again to drop it. Escape cancels."
    );

    Ok(())
}

#[laravel::test]
async fn the_theme_is_sent_as_css_variables(app: Application) -> laravel::Result<()> {
    let page = props(&app.get("/admin").await);
    let theme = &page["admin"]["theme"];

    let css = theme["css"].as_str().unwrap();
    assert!(css.contains("--primary-600"), "{css}");
    assert!(css.contains("--primary-400"), "{css}");
    assert_eq!(theme["darkMode"], "auto");

    Ok(())
}
