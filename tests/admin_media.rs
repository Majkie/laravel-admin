use app::models::Post;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn token(app: &Application, attachment: Attachment) -> String {
    let response = app
        .post("/admin/-/uploads")
        .header("Accept", "application/json")
        .attach("file", attachment)
        .await;
    response.assert_ok();
    response.json()["token"].as_str().unwrap().to_owned()
}

#[laravel::test]
async fn a_post_saves_its_cover_attachments_and_rich_text(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let public = storage::fake("public")?;

    let cover = token(&app, Attachment::fake_image("cover.png", 8, 8)).await;
    let report = token(&app, Attachment::from_data(b"a,b\n1,2\n".to_vec(), "report.csv")).await;

    let response = app
        .post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({
            "title": "With media",
            "status": "draft",
            "cover": cover,
            "attachments": [report],
            "summary": "<p>Hello <script>alert(1)</script><strong>there</strong></p>",
            "notes": "# Notes",
        }))
        .await;
    assert!(
        response.status().is_redirection() || response.status().is_success(),
        "{}",
        response.text()
    );

    let post = Post::query()
        .filter(Post::title.eq("With media"))
        .first()
        .await?
        .expect("saved");
    let cover = post.cover.expect("cover");
    assert!(cover.starts_with("posts/covers/") && cover.ends_with(".png"), "{cover}");
    public.assert_exists(&cover).await;
    assert_eq!(post.summary.as_deref(), Some("<p>Hello <strong>there</strong></p>"));
    assert_eq!(post.notes.as_deref(), Some("# Notes"));
    let attachments = post.attachments.expect("attachments");
    assert!(attachments[0].as_str().unwrap().starts_with("posts/attachments/"));

    let index = app.get("/admin/posts").await;
    let rows = index
        .assert_inertia()
        .prop("table.rows.data")
        .cloned()
        .unwrap_or(Value::Null);
    let shown = rows[0]["values"]["cover"].as_str().unwrap_or_default();
    assert!(shown.ends_with(&cover) && shown.contains("storage"), "{shown}");
    Ok(())
}

#[laravel::test]
async fn a_post_refuses_a_cover_that_was_not_uploaded(app: Application) -> laravel::Result<()> {
    let _public = storage::fake("public")?;
    let response = app
        .post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Forged", "status": "draft", "cover": "posts/covers/forged.png" }))
        .await;
    response.assert_status(422);
    assert!(
        response.json()["errors"]["cover"][0]
            .as_str()
            .unwrap()
            .contains("not uploaded")
    );
    Ok(())
}

#[laravel::test]
async fn replacing_removing_and_deleting_delete_the_stored_files(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let public = storage::fake("public")?;

    let first = token(&app, Attachment::fake_image("one.png", 8, 8)).await;
    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Files", "status": "draft", "cover": first }))
        .await;
    let post = Post::query()
        .filter(Post::title.eq("Files"))
        .first()
        .await?
        .expect("saved");
    let one = post.cover.clone().expect("cover");
    public.assert_exists(&one).await;

    let second = token(&app, Attachment::fake_image("two.png", 8, 8)).await;
    app.put(format!("/admin/posts/{}", post.id))
        .header("Accept", "application/json")
        .json(json!({ "title": "Files", "status": "draft", "cover": second }))
        .await;
    let post = Post::find(post.id).await?.expect("post");
    let two = post.cover.clone().expect("cover");
    assert_ne!(one, two);
    public.assert_missing(&one).await;
    public.assert_exists(&two).await;

    app.put(format!("/admin/posts/{}", post.id))
        .header("Accept", "application/json")
        .json(json!({ "title": "Files", "status": "draft", "cover": null }))
        .await;
    public.assert_missing(&two).await;

    let third = token(&app, Attachment::fake_image("three.png", 8, 8)).await;
    app.put(format!("/admin/posts/{}", post.id))
        .header("Accept", "application/json")
        .json(json!({ "title": "Files", "status": "draft", "cover": third }))
        .await;
    let three = Post::find(post.id).await?.expect("post").cover.expect("cover");
    public.assert_exists(&three).await;

    app.delete(format!("/admin/posts/{}", post.id)).await;
    public.assert_missing(&three).await;
    Ok(())
}
