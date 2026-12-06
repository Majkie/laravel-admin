use app::models::{Post, Team, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_admin::activity::{ActivityEntry, NewActivity};
use laravel_admin::tokens;
use serde_json::json;

async fn team(name: &str, slug: &str, member: &User) -> laravel::Result<Team> {
    let team = create!(Team { name, slug }).await?;
    team.users().attach(member).await?;
    Ok(team)
}

#[laravel::test(app = app::testing::create_tenant)]
async fn activity_is_scoped_to_the_current_tenant(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    let acme = team("Acme", "acme", &alice).await?;
    let initech = team("Initech", "initech", &alice).await?;

    app.post("/admin/acme/posts")
        .acting_as(&alice)
        .form([("title", "New one"), ("status", "draft")])
        .await
        .assert_redirect_to("/admin/acme/posts");
    NewActivity::ui("posts", "update")
        .actor(alice.id)
        .tenant(initech.id)
        .record()
        .await?;
    NewActivity::ui("posts", "delete")
        .actor(alice.id)
        .tenant(initech.id)
        .record()
        .await?;

    let stored = ActivityEntry::query().order_by(ActivityEntry::id.asc()).get().await?;
    assert_eq!(stored[0].operation, "create");
    assert_eq!(stored[0].tenant.as_deref(), Some(acme.id.to_string().as_str()));

    app.get("/admin/acme/activity")
        .acting_as(&alice)
        .await
        .assert_inertia()
        .equals("table.rows.total", 1)
        .equals("table.rows.data.0.values.operation", "create");
    app.get("/admin/initech/activity")
        .acting_as(&alice)
        .await
        .assert_inertia()
        .equals("table.rows.total", 2);

    assert_eq!(Post::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn token_entries_carry_the_tenant_and_the_reveal_url_stays_inside_it(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    let acme = team("Acme", "acme", &alice).await?;

    let created = app
        .post("/admin/acme/access-tokens")
        .acting_as(&alice)
        .from("/admin/acme/access-tokens")
        .json(json!({ "name": "Claude" }))
        .follow_redirects()
        .await;
    let inertia = created.assert_inertia();
    let url = inertia.page().flash["accessToken"]["revealUrl"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(url.starts_with("/admin/acme/access-tokens/reveal/"));

    let secret = app.get(&url).acting_as(&alice).await.json()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(tokens::authenticate_secret(&secret).await?.is_some());
    app.get(&url).acting_as(&alice).await.assert_status(404);

    let stored = ActivityEntry::query().get().await?;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].resource, "access-tokens");
    assert_eq!(stored[0].tenant.as_deref(), Some(acme.id.to_string().as_str()));

    Ok(())
}
