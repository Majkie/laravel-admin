use app::models::{Author, Tag};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_view_action_without_a_view_page_is_left_out(app: Application) -> laravel::Result<()> {
    let tag = create!(Tag { name: "news" }).await?;
    let author = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;

    let page = app.get("/admin/tags").await.assert_inertia();
    page.equals("table.actions.0.name", "edit")
        .has_count("table.actions", 2);

    let page = app.get("/admin/authors").await.assert_inertia();
    page.equals("table.actions.0.name", "view");

    app.get(format!("/admin/authors/{}", author.id)).await.assert_ok();
    app.get(format!("/admin/tags/{}", tag.id)).await.assert_not_found();
    Ok(())
}
