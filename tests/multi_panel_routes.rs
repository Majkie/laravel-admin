mod multi_panel_support;

use app::models::User;
use laravel::testing::prelude::*;
use multi_panel_support::{chained, separate};

fn labels(navigation: &serde_json::Value) -> Vec<String> {
    navigation
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["items"].as_array().cloned().unwrap_or_default())
        .map(|item| item["label"].as_str().unwrap().to_owned())
        .collect()
}

async fn both_serve_their_own_resources(app: Application) {
    app.get("/admin/posts").await.assert_ok();
    app.get("/admin/authors").await.assert_ok();
    app.get("/admin/tags").await.assert_ok();
    app.get("/app/posts").await.assert_ok();
    app.get("/app/countries").await.assert_ok();
    app.get("/app/tags").await.assert_ok();

    app.get("/admin/countries").await.assert_not_found();
    app.get("/app/authors").await.assert_not_found();
    app.post("/app/authors")
        .json(serde_json::json!({ "name": "A", "email": "a@example.com" }))
        .await
        .assert_not_found();
}

#[laravel::test(app = chained)]
async fn one_provider_with_two_panels_serves_each_resource_set(app: Application) {
    both_serve_their_own_resources(app).await;
}

#[laravel::test(app = separate)]
async fn two_providers_serve_each_resource_set(app: Application) {
    both_serve_their_own_resources(app).await;
}

#[laravel::test(app = chained)]
async fn shared_props_and_navigation_belong_to_the_panel(app: Application) {
    let admin = app.get("/admin").await;
    let admin = admin.assert_inertia();
    admin
        .equals("admin.id", "admin")
        .equals("admin.name", "Admin")
        .equals("admin.path", "/admin")
        .equals("admin.uploadUrl", "/admin/-/uploads")
        .equals("admin.searchUrl", "/admin/-/search");
    let admin_labels = labels(admin.prop("admin.navigation").unwrap());
    assert!(admin_labels.contains(&"Authors".to_owned()));
    assert!(!admin_labels.contains(&"Countries".to_owned()));

    let portal = app.get("/app").await;
    let portal = portal.assert_inertia();
    portal
        .equals("admin.id", "app")
        .equals("admin.name", "Portal")
        .equals("admin.path", "/app")
        .equals("admin.uploadUrl", "/app/-/uploads")
        .equals("admin.searchUrl", "/app/-/search");
    let portal_labels = labels(portal.prop("admin.navigation").unwrap());
    assert!(portal_labels.contains(&"Tags".to_owned()), "{portal_labels:?}");
    assert!(!portal_labels.contains(&"Authors".to_owned()));
    assert!(
        portal
            .prop("admin.navigation")
            .unwrap()
            .to_string()
            .contains("/app/tags")
    );
    assert!(!portal.prop("admin.navigation").unwrap().to_string().contains("/admin/"));
}

#[laravel::test(app = chained)]
async fn links_stay_inside_the_panel(app: Application) {
    let response = app.get("/app/posts").await;
    let page = response.assert_inertia();
    let text = page.prop("admin.navigation").unwrap().to_string();
    assert!(text.contains("/app/posts") && !text.contains("\"/admin"));
}

#[laravel::test(app = chained)]
async fn the_shared_user_is_loaded_per_panel(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    for path in ["/admin", "/app"] {
        app.get(path)
            .acting_as(&user)
            .await
            .assert_inertia()
            .equals("admin.user.name", user.name.clone());
    }
    Ok(())
}

#[test]
#[should_panic(expected = "two admin panels use the id `admin`")]
fn duplicate_ids_in_one_provider_panic() {
    let _ = multi_panel_support::builder()
        .with_providers(|providers| {
            providers.add(
                laravel_admin::AdminServiceProvider::new(|panel| panel.path("/one")).panel(|panel| panel.path("/two")),
            );
        })
        .create();
}

#[test]
#[should_panic(expected = "two admin panels use the id `admin`")]
fn duplicate_ids_across_providers_panic() {
    let app = multi_panel_support::builder()
        .with_providers(|providers| {
            providers.add(laravel_admin::AdminServiceProvider::new(|panel| panel.path("/one")));
            providers.add(laravel_admin::AdminServiceProvider::new(|panel| panel.path("/two")));
        })
        .create();
    laravel::testing::__run(async move {
        let _ = app.get("/one").await;
    });
}

#[test]
#[should_panic(expected = "both live at")]
fn duplicate_paths_panic() {
    let _ = multi_panel_support::builder()
        .with_providers(|providers| {
            providers.add(
                laravel_admin::AdminServiceProvider::new(|panel| panel.path("/same"))
                    .panel(|panel| panel.id("other").path("/same")),
            );
        })
        .create();
}
