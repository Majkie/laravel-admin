use app::models::{Post, Setting, Team, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct World {
    alice: User,
    bob: User,
}

async fn world() -> laravel::Result<World> {
    let alice = User::factory().create().await?;
    let bob = User::factory().create().await?;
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
    acme.users().attach(&alice).await?;
    globex.users().attach(&bob).await?;
    create!(Post {
        title: "Shared words acme",
        team_id: acme.id
    })
    .await?;
    create!(Post {
        title: "Shared words globex",
        team_id: globex.id
    })
    .await?;
    Ok(World { alice, bob })
}

async fn stored(name: &str) -> laravel::Result<Option<String>> {
    Ok(Setting::query()
        .filter(Setting::name.eq(name))
        .first()
        .await?
        .and_then(|setting| setting.value))
}

fn titles(body: &Value) -> Vec<String> {
    body["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["results"].as_array().unwrap().iter())
        .map(|result| result["title"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test(app = app::testing::create_tenant)]
async fn a_member_uses_the_form_page_under_the_tenant_prefix(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("/admin/acme/settings/general")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals(
            "action",
            json!({ "url": "/admin/acme/settings/general", "method": "post" }),
        )
        .equals("form.stateUrl", "/admin/acme/settings/general/form-state")
        .equals("headerActions.actionsUrl", "/admin/acme/settings/general/actions");

    app.post("/admin/acme/settings/general")
        .acting_as(&world.alice)
        .header("Accept", "application/json")
        .json(json!({ "site_name": "Acme site", "posts_per_page": 12, "maintenance": false }))
        .await
        .assert_redirect_to("/admin/acme/settings/general");
    assert_eq!(stored("site_name").await?.as_deref(), Some("Acme site"));

    app.post("/admin/acme/settings/general")
        .acting_as(&world.alice)
        .header("Accept", "application/json")
        .json(json!({ "posts_per_page": 12, "maintenance": false }))
        .await
        .assert_status(422);

    let state = app
        .post("/admin/acme/settings/general/form-state")
        .acting_as(&world.alice)
        .header("Accept", "application/json")
        .json(json!({
            "state": { "site_name": "", "maintenance": true },
            "previous": { "maintenance": false },
            "changed": ["maintenance"],
            "validate": ["site_name"],
        }))
        .await;
    state.assert_ok();
    assert_eq!(state.json()["errors"]["site_name"], "The Site name field is required.");

    app.get("/admin/acme/settings/general/options/nothing")
        .acting_as(&world.alice)
        .await
        .assert_not_found();

    app.post("/admin/acme/settings/general/actions/reset")
        .acting_as(&world.alice)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_redirect();
    assert_eq!(stored("site_name").await?, None);

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn a_user_outside_the_tenant_reaches_none_of_the_form_page_routes(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    Setting::put("site_name", Some("Untouched".into())).await?;

    app.get("/admin/globex/settings/general")
        .acting_as(&world.alice)
        .await
        .assert_not_found();
    app.post("/admin/globex/settings/general")
        .acting_as(&world.alice)
        .header("Accept", "application/json")
        .json(json!({ "site_name": "Hacked", "posts_per_page": 12, "maintenance": false }))
        .await
        .assert_not_found();
    app.post("/admin/globex/settings/general/form-state")
        .acting_as(&world.alice)
        .header("Accept", "application/json")
        .json(json!({ "state": {}, "previous": {}, "changed": [], "validate": [] }))
        .await
        .assert_not_found();
    app.get("/admin/globex/settings/general/options/nothing")
        .acting_as(&world.alice)
        .await
        .assert_not_found();
    app.post("/admin/globex/settings/general/actions/reset")
        .acting_as(&world.alice)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_not_found();
    app.post("/admin/acme/settings/general")
        .header("Accept", "application/json")
        .json(json!({ "site_name": "Guest", "posts_per_page": 12, "maintenance": false }))
        .await
        .assert_not_found();

    assert_eq!(stored("site_name").await?.as_deref(), Some("Untouched"));

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn search_results_never_cross_tenants(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let acme = app.get("/admin/acme/-/search?q=shared").acting_as(&world.alice).await;
    acme.assert_ok();
    assert_eq!(titles(&acme.json()), ["Shared words acme"]);

    let globex = app.get("/admin/globex/-/search?q=shared").acting_as(&world.bob).await;
    globex.assert_ok();
    assert_eq!(titles(&globex.json()), ["Shared words globex"]);

    app.get("/admin/globex/-/search?q=shared")
        .acting_as(&world.alice)
        .await
        .assert_not_found();

    Ok(())
}
