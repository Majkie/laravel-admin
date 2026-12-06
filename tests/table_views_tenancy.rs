mod tenancy_support;

use app::models::Team;
use laravel::testing::prelude::*;
use serde_json::json;
use tenancy_support::{build, world};

fn domain_views() -> Application {
    build(|panel| {
        panel
            .tenant::<Team>()
            .tenant_domain("{tenant}.example.com")
            .saved_views()
    })
}

fn path_views() -> Application {
    build(|panel| panel.tenant::<Team>().saved_views())
}

#[laravel::test(app = domain_views)]
async fn saved_views_belong_to_one_subdomain_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("http://acme.example.com/admin/posts/actions/views:save")
        .acting_as(&world.alice)
        .from("http://acme.example.com/admin/posts")
        .json(json!({ "name": "Mine", "default": true, "state": { "sort": "-title" } }))
        .await
        .assert_redirect();

    app.get("http://acme.example.com/admin/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("table.views.saved.0.name", "Mine")
        .equals("table.sort.column", "title");
    app.get("http://initech.example.com/admin/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("table.views.saved", json!([]));
    Ok(())
}

#[laravel::test(app = path_views)]
async fn saved_views_belong_to_one_path_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("/admin/acme/posts/actions/views:save")
        .acting_as(&world.alice)
        .from("/admin/acme/posts")
        .json(json!({ "name": "Mine", "state": {} }))
        .await
        .assert_redirect();

    app.get("/admin/acme/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("table.views.saved.0.name", "Mine");
    app.get("/admin/initech/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("table.views.saved", json!([]));
    Ok(())
}
