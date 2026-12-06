use app::models::Setting;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn stored(name: &str) -> laravel::Result<Option<String>> {
    Ok(Setting::query()
        .filter(Setting::name.eq(name))
        .first()
        .await?
        .and_then(|setting| setting.value))
}

#[laravel::test]
async fn a_form_page_renders_its_form_with_the_filled_values(app: Application) -> laravel::Result<()> {
    Setting::put("site_name", Some("Playground".into())).await?;
    Setting::put("posts_per_page", Some("25".into())).await?;
    Setting::put("maintenance", Some("1".into())).await?;

    let response = app.get("/admin/settings/general").await;
    assert_eq!(response.assert_inertia().page().component, "admin/FormPage");
    response
        .assert_inertia()
        .equals("title", "General")
        .equals("submitLabel", "Save changes")
        .equals("action", json!({ "url": "/admin/settings/general", "method": "post" }))
        .equals("form.stateUrl", "/admin/settings/general/form-state")
        .equals("values.site_name", "Playground")
        .equals("values.posts_per_page", 25)
        .equals("values.maintenance", true)
        .equals("canSave", true)
        .equals("headerActions.actions.0.name", "reset")
        .equals("headerActions.actionsUrl", "/admin/settings/general/actions")
        .equals(
            "breadcrumbs",
            json!([
                { "label": "Dashboard", "url": "/admin" },
                { "label": "General", "url": null },
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn a_form_page_without_stored_values_uses_the_field_defaults(app: Application) -> laravel::Result<()> {
    app.get("/admin/settings/general")
        .await
        .assert_inertia()
        .equals("values.posts_per_page", 15)
        .equals("values.maintenance", false);

    Ok(())
}

#[laravel::test]
async fn saving_validates_the_input_and_stores_it(app: Application) -> laravel::Result<()> {
    app.post("/admin/settings/general")
        .header("Accept", "application/json")
        .json(json!({
            "site_name": "My site",
            "tagline": "Shiny",
            "contact_email": "hi@example.com",
            "posts_per_page": 30,
            "maintenance": false,
        }))
        .await
        .assert_redirect_to("/admin/settings/general");

    assert_eq!(stored("site_name").await?.as_deref(), Some("My site"));
    assert_eq!(stored("tagline").await?.as_deref(), Some("Shiny"));
    assert_eq!(stored("posts_per_page").await?.as_deref(), Some("30"));
    assert_eq!(stored("maintenance").await?.as_deref(), Some("0"));

    app.get("/admin/settings/general")
        .await
        .assert_inertia()
        .equals("values.site_name", "My site")
        .equals("values.posts_per_page", 30);

    Ok(())
}

#[laravel::test]
async fn invalid_input_is_refused_with_the_forms_rules(app: Application) -> laravel::Result<()> {
    app.post("/admin/settings/general")
        .header("Accept", "application/json")
        .json(json!({ "tagline": "No name", "posts_per_page": 15, "maintenance": false }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[("site_name", "The Site name field is required.")]);

    app.post("/admin/settings/general")
        .header("Accept", "application/json")
        .json(json!({ "site_name": "Ok", "contact_email": "nope", "posts_per_page": 15, "maintenance": false }))
        .await
        .assert_status(422);
    app.post("/admin/settings/general")
        .header("Accept", "application/json")
        .json(json!({ "site_name": "Ok", "posts_per_page": 500, "maintenance": false }))
        .await
        .assert_status(422);

    assert_eq!(stored("site_name").await?, None);

    Ok(())
}

#[laravel::test]
async fn reactive_fields_work_like_resource_forms(app: Application) -> laravel::Result<()> {
    app.get("/admin/settings/general")
        .await
        .assert_inertia()
        .equals("form.fields.5.name", "maintenance_message")
        .equals(
            "form.fields.5.visibleWhen",
            json!({ "op": "eq", "field": "maintenance", "value": true }),
        );

    app.post("/admin/settings/general")
        .header("Accept", "application/json")
        .json(json!({ "site_name": "Ok", "posts_per_page": 15, "maintenance": true }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[("maintenance_message", "The Maintenance message field is required.")]);

    app.post("/admin/settings/general")
        .header("Accept", "application/json")
        .json(json!({
            "site_name": "Ok",
            "posts_per_page": 15,
            "maintenance": false,
            "maintenance_message": "ignored while hidden",
        }))
        .await
        .assert_redirect();
    assert_eq!(stored("maintenance_message").await?, None);

    app.post("/admin/settings/general")
        .header("Accept", "application/json")
        .json(json!({
            "site_name": "Ok",
            "posts_per_page": 15,
            "maintenance": true,
            "maintenance_message": "Back soon",
        }))
        .await
        .assert_redirect();
    assert_eq!(stored("maintenance_message").await?.as_deref(), Some("Back soon"));

    Ok(())
}

#[laravel::test]
async fn live_requests_reach_the_pages_form(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/admin/settings/general/form-state")
        .header("Accept", "application/json")
        .json(json!({
            "state": { "site_name": "", "maintenance": true },
            "previous": { "maintenance": false },
            "changed": ["maintenance"],
            "validate": ["site_name"],
        }))
        .await;
    response.assert_ok();

    let body: Value = response.json();
    assert_eq!(body["errors"]["site_name"], json!("The Site name field is required."));

    Ok(())
}

#[laravel::test]
async fn header_actions_run_on_the_page(app: Application) -> laravel::Result<()> {
    Setting::put("site_name", Some("Playground".into())).await?;

    app.post("/admin/settings/general/actions/reset")
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_redirect();
    assert_eq!(stored("site_name").await?, None);

    app.post("/admin/settings/general/actions/missing")
        .json(json!({}))
        .await
        .assert_not_found();

    Ok(())
}
