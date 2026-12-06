mod tenancy_support;

use app::models::{Post, Team};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_admin::{Form, Resource, Table, TextColumn, TextInput};
use serde_json::json;
use tenancy_support::{build, world};

#[laravel::input(fills = Post)]
#[validate(anyone)]
struct TitleInput {
    title: String,
    team_id: Option<i64>,
}

struct UniqueTitles;

impl Resource for UniqueTitles {
    type Model = Post;
    type Input = TitleInput;

    fn slug() -> String {
        "unique-titles".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required().unique(Post::title))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title"))
    }
}

struct EveryTenantsTitles;

impl Resource for EveryTenantsTitles {
    type Model = Post;
    type Input = TitleInput;

    fn slug() -> String {
        "global-titles".into()
    }

    fn form(form: Form) -> Form {
        form.field(
            TextInput::make("title")
                .required()
                .unique_without_tenant_scope(Post::title),
        )
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title"))
    }
}

fn unique_app() -> Application {
    build(|panel| {
        panel
            .tenant::<Team>()
            .resource::<UniqueTitles>()
            .resource::<EveryTenantsTitles>()
    })
}

#[laravel::test(app = unique_app)]
async fn the_same_value_is_fine_in_two_tenants(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    for (team, user) in [
        ("acme", &world.alice),
        ("initech", &world.alice),
        ("globex", &world.bob),
    ] {
        app.post(format!("/admin/{team}/unique-titles"))
            .acting_as(user)
            .form([("title", "Shared title")])
            .await
            .assert_redirect_to(format!("/admin/{team}/unique-titles"));
    }
    assert_eq!(Post::query().filter(Post::title.eq("Shared title")).count().await?, 3);

    Ok(())
}

#[laravel::test(app = unique_app)]
async fn a_duplicate_inside_a_tenant_is_rejected(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("/admin/acme/unique-titles")
        .acting_as(&world.alice)
        .form([("title", "Acme post")])
        .await
        .assert_invalid(&["title"]);
    assert_eq!(Post::query().filter(Post::title.eq("Acme post")).count().await?, 1);

    app.post("/admin/globex/unique-titles")
        .acting_as(&world.bob)
        .form([("title", "Acme post")])
        .await
        .assert_redirect_to("/admin/globex/unique-titles");

    Ok(())
}

#[laravel::test(app = unique_app)]
async fn editing_keeps_the_records_own_value_and_still_checks_the_others(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let other = create!(Post {
        title: "Second",
        team_id: world.acme.id
    })
    .await?;

    app.put(format!("/admin/acme/unique-titles/{}", world.acme_post.id))
        .acting_as(&world.alice)
        .form([("title", "Acme post")])
        .await
        .assert_redirect_to("/admin/acme/unique-titles");
    app.put(format!("/admin/acme/unique-titles/{}", world.acme_post.id))
        .acting_as(&world.alice)
        .form([("title", "Second")])
        .await
        .assert_invalid(&["title"]);
    app.put(format!("/admin/acme/unique-titles/{}", other.id))
        .acting_as(&world.alice)
        .form([("title", "Globex post")])
        .await
        .assert_redirect_to("/admin/acme/unique-titles");
    app.assert_database_has("posts", json!({ "id": other.id, "title": "Globex post" }))
        .await;

    Ok(())
}

#[laravel::test(app = unique_app)]
async fn live_validation_on_blur_uses_the_same_scope(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let check = |title: &'static str| {
        app.post("/admin/acme/unique-titles/form-state")
            .acting_as(&world.alice)
            .json(json!({ "state": { "title": title }, "previous": {}, "changed": ["title"], "validate": ["title"] }))
    };

    let taken = check("Acme post").await;
    assert!(taken.json()["errors"]["title"].is_string(), "{}", taken.json());

    let free = check("Globex post").await;
    assert!(free.json()["errors"].get("title").is_none(), "{}", free.json());

    Ok(())
}

#[laravel::test(app = unique_app)]
async fn a_field_can_check_across_every_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("/admin/acme/global-titles")
        .acting_as(&world.alice)
        .form([("title", "Globex post")])
        .await
        .assert_invalid(&["title"]);

    Ok(())
}

#[laravel::test(app = unique_app)]
async fn the_explicit_rule_is_scoped_while_a_tenant_is_active(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    assert!(laravel_admin::tenancy::table_condition("posts").is_none());
    let _ = laravel_admin::tenancy::unique(Post::title);
    app.get("/admin/acme/unique-titles")
        .acting_as(&world.alice)
        .await
        .assert_ok();

    Ok(())
}
