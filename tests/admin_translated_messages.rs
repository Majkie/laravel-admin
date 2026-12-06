use app::models::Post;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn action_notifications_follow_the_locale(app: Application) -> laravel::Result<()> {
    let first = create!(Post { title: "One" }).await?;
    let second = create!(Post { title: "Two" }).await?;
    let switched = app
        .post("/admin/-/locale")
        .from("/admin")
        .json(json!({ "locale": "cs" }))
        .await;

    app.post("/admin/posts/actions/delete_bulk")
        .from("/admin/posts")
        .with_cookies_from(&switched)
        .json(json!({ "keys": [first.id, second.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Smazáno (články): 2.");

    let other = create!(Post { title: "Three" }).await?;
    app.post("/admin/posts/actions/delete")
        .from("/admin/posts")
        .json(json!({ "keys": [other.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Post deleted.");
    Ok(())
}
