//! Preset views and the saved views of each user.

use app::models::{Post, User};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn titles(response: &TestResponse) -> Vec<String> {
    let mut titles: Vec<String> = response
        .assert_inertia()
        .prop("table.rows.data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|row| row["values"]["title"].as_str().unwrap_or_default().to_owned())
        .collect();
    titles.sort();
    titles
}

async fn seed() -> laravel::Result<()> {
    create!(Post {
        title: "Alpha",
        status: "published"
    })
    .await?;
    create!(Post {
        title: "Bravo",
        status: "draft"
    })
    .await?;
    create!(Post {
        title: "Charlie",
        status: "draft",
        featured: true
    })
    .await?;
    Ok(())
}

async fn save(app: &Application, user: &User, body: Value) -> TestResponse {
    app.post("/admin/posts/actions/views:save")
        .acting_as(user)
        .from("/admin/posts")
        .json(body)
        .await
}

#[laravel::test(app = app::testing::create)]
async fn preset_views_narrow_the_rows_on_the_server(app: Application) -> laravel::Result<()> {
    seed().await?;

    let all = app.get("/admin/posts").await;
    assert_eq!(titles(&all), ["Alpha", "Bravo", "Charlie"]);
    all.assert_inertia()
        .equals(
            "table.views.presets.0",
            json!({ "slug": "published", "label": "Published" }),
        )
        .equals("table.views.presets.2.slug", "featured")
        .equals("table.views.active", Value::Null)
        .equals("table.views.savable", false);

    let drafts = app.get("/admin/posts?view=drafts").await;
    assert_eq!(titles(&drafts), ["Bravo", "Charlie"]);
    drafts
        .assert_inertia()
        .equals("table.views.active", "drafts")
        .equals("table.rows.total", 2);

    let unknown = app.get("/admin/posts?view=nope").await;
    assert_eq!(titles(&unknown).len(), 3);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn users_save_switch_default_and_delete_their_own_views(app: Application) -> laravel::Result<()> {
    seed().await?;
    let ann = User::factory().create().await?;
    let bob = User::factory().create().await?;

    save(
        &app,
        &ann,
        json!({
            "name": "  Draft backlog ",
            "default": true,
            "state": {
                "search": "",
                "sort": "-title",
                "filters": { "status": "draft", "unknown": "x" },
                "hidden": ["updated_at", "nope"],
            },
        }),
    )
    .await
    .assert_redirect();

    let page = app.get("/admin/posts").acting_as(&ann).await;
    assert_eq!(
        titles(&page),
        ["Bravo", "Charlie"],
        "the default view applies to a bare visit"
    );
    page.assert_inertia()
        .equals("table.views.savable", true)
        .equals("table.views.saved.0.name", "Draft backlog")
        .equals("table.views.saved.0.default", true)
        .equals("table.views.saved.0.state.filters", json!({ "status": "draft" }))
        .equals("table.views.saved.0.state.hidden", json!(["updated_at"]))
        .equals("table.sort.column", "title")
        .equals("table.sort.direction", "desc")
        .equals("table.views.hidden", json!(["updated_at"]));

    let explicit = app.get("/admin/posts?filters[status]=published").acting_as(&ann).await;
    assert_eq!(
        titles(&explicit),
        ["Alpha"],
        "any parameter of its own skips the default"
    );

    let others = app.get("/admin/posts").acting_as(&bob).await;
    assert_eq!(titles(&others).len(), 3);
    others
        .assert_inertia()
        .equals("table.views.saved", json!([]))
        .missing("table.views.hidden");

    save(
        &app,
        &ann,
        json!({ "name": "Draft backlog", "state": { "search": "bravo" } }),
    )
    .await
    .assert_redirect();
    let renamed = app.get("/admin/posts?filters[status]=published").acting_as(&ann).await;
    renamed
        .assert_inertia()
        .equals("table.views.saved.0.state.search", "bravo")
        .equals("table.views.saved.0.default", true);

    let id = renamed
        .assert_inertia()
        .prop("table.views.saved.0.id")
        .and_then(Value::as_i64)
        .unwrap_or_default();
    app.post("/admin/posts/actions/views:delete")
        .acting_as(&bob)
        .json(json!({ "id": id }))
        .await
        .assert_redirect();
    let still = app.get("/admin/posts?filters[status]=published").acting_as(&ann).await;
    still.assert_inertia().equals("table.views.saved.0.id", id);

    app.post("/admin/posts/actions/views:default")
        .acting_as(&ann)
        .json(json!({ "id": null }))
        .await
        .assert_redirect();
    let bare = app.get("/admin/posts").acting_as(&ann).await;
    assert_eq!(titles(&bare).len(), 3);
    bare.assert_inertia().equals("table.views.saved.0.default", false);

    app.post("/admin/posts/actions/views:delete")
        .acting_as(&ann)
        .json(json!({ "id": id }))
        .await
        .assert_redirect();
    let gone = app.get("/admin/posts").acting_as(&ann).await;
    gone.assert_inertia().equals("table.views.saved", json!([]));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn saving_needs_a_signed_in_user_and_a_name(app: Application) -> laravel::Result<()> {
    let ann = User::factory().create().await?;

    app.post("/admin/posts/actions/views:save")
        .json(json!({ "name": "Mine", "state": {} }))
        .await
        .assert_forbidden();

    let nameless = save(&app, &ann, json!({ "name": "  ", "state": {} })).await;
    assert_eq!(nameless.status().as_u16(), 422, "{}", nameless.status());
    Ok(())
}
