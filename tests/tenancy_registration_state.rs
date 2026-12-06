mod tenancy_support;

use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tenancy_support::world;

#[laravel::test(app = app::testing::create_tenant)]
async fn the_registration_wizard_checks_a_step(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("/admin/new")
        .acting_as(&world.bob)
        .await
        .assert_inertia()
        .equals("form.stateUrl", "/admin/new/form-state");

    let response = app
        .post("/admin/new/form-state")
        .acting_as(&world.bob)
        .header("Accept", "application/json")
        .json(json!({
            "state": { "name": "", "slug": "" },
            "previous": {},
            "changed": [],
            "validate": ["name"],
        }))
        .await;
    response.assert_ok();
    let body: Value = response.json();
    assert_eq!(body["errors"]["name"], json!("The Name field is required."));
    assert!(body["errors"].get("slug").is_none());

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn the_profile_wizard_checks_a_step(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let response = app
        .post("/admin/acme/profile/form-state")
        .acting_as(&world.alice)
        .header("Accept", "application/json")
        .json(json!({
            "state": { "name": "", "slug": "acme" },
            "previous": {},
            "changed": [],
            "validate": ["name"],
        }))
        .await;
    response.assert_ok();
    let body: Value = response.json();
    assert_eq!(body["errors"]["name"], json!("The Name field is required."));

    app.post("/admin/globex/profile/form-state")
        .acting_as(&world.alice)
        .header("Accept", "application/json")
        .json(json!({ "state": {}, "previous": {}, "changed": [], "validate": [] }))
        .await
        .assert_not_found();

    Ok(())
}
