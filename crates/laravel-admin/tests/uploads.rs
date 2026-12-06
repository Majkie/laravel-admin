use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::http::client::Attachment;
use laravel::prelude::*;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel_admin::{
    AdminServiceProvider, EditorTool, FileUpload, Form, ImageUpload, MarkdownEditor, RichEditor, Visibility,
    prune_uploads, sanitize_html,
};
use serde_json::{Map, Value, json};

fn form() -> Form {
    Form::make()
        .field(ImageUpload::make("cover").max_size(64).directory("covers"))
        .field(
            FileUpload::make("documents")
                .multiple()
                .max_files(2)
                .accepted_types(["application/pdf", ".csv"])
                .directory("docs")
                .disk("local"),
        )
        .field(RichEditor::make("body").toolbar([EditorTool::Bold, EditorTool::Italic, EditorTool::BulletList]))
        .field(MarkdownEditor::make("notes"))
}

async fn save(request: Request) -> laravel::Result<Json<Map<String, Value>>> {
    Ok(Json(form().validate(&request).await?))
}

fn app() -> Application {
    let configure: ApplicationBuilder = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("SESSION_DRIVER", "memory"), ("INERTIA_SSR", "false")])
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| panel.path("/admin").guest()));
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.post("/save", save);
            });
        });
    configure.create()
}

async fn upload(app: &Application, attachment: Attachment, fields: &[(&str, &str)]) -> TestResponse {
    app.post("/admin/-/uploads")
        .header("Accept", "application/json")
        .attach("file", attachment)
        .form(fields.to_vec())
        .await
}

async fn token(app: &Application, attachment: Attachment) -> String {
    let response = upload(app, attachment, &[]).await;
    response.assert_ok();
    response.json()["token"].as_str().unwrap().to_owned()
}

async fn submit(app: &Application, input: Value) -> TestResponse {
    app.post("/save").header("Accept", "application/json").json(input).await
}

#[laravel::test(app = app)]
async fn the_endpoint_accepts_a_file_and_the_form_moves_it_to_its_disk(app: Application) -> laravel::Result<()> {
    let local = storage::fake("local")?;
    let public = storage::fake("public")?;

    let token = token(&app, Attachment::fake_image("cover.png", 8, 8)).await;
    assert!(token.starts_with("upload:"));

    let response = submit(&app, json!({ "cover": token })).await;
    response.assert_ok();
    let path = response.json()["cover"].as_str().unwrap().to_owned();
    assert!(path.starts_with("covers/") && path.ends_with(".png"), "{path}");
    public.assert_exists(&path).await;
    local
        .assert_missing(&format!("admin-uploads/tmp/{}", path.trim_start_matches("covers/")))
        .await;
    Ok(())
}

#[laravel::test(app = app)]
async fn the_endpoint_rejects_files_that_are_too_large_or_of_another_type(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;

    let large = upload(&app, Attachment::fake_image("big.png", 8, 8), &[("max_size", "0")]).await;
    large.assert_status(422);
    assert!(large.json()["errors"]["file"][0].as_str().unwrap().contains("larger"));

    let other = upload(
        &app,
        Attachment::fake_image("pic.png", 8, 8),
        &[("accept", "application/pdf,.csv")],
    )
    .await;
    other.assert_status(422);
    assert!(
        other.json()["errors"]["file"][0]
            .as_str()
            .unwrap()
            .contains("not accepted")
    );

    let csv = upload(
        &app,
        Attachment::from_data(b"a,b\n1,2\n".to_vec(), "rows.csv"),
        &[("accept", "application/pdf,.csv")],
    )
    .await;
    csv.assert_ok();
    Ok(())
}

#[laravel::test(app = app)]
async fn the_form_enforces_its_own_limits_whatever_the_browser_asked(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _public = storage::fake("public")?;

    let large = token(&app, Attachment::fake("cover.png", 100)).await;
    let response = submit(&app, json!({ "cover": large })).await;
    response.assert_status(422);

    let wrong = token(&app, Attachment::fake_image("cover.png", 8, 8)).await;
    let response = submit(&app, json!({ "documents": [wrong] })).await;
    response.assert_status(422);
    assert!(
        response.json()["errors"]["documents"][0]
            .as_str()
            .unwrap()
            .contains("type")
    );
    Ok(())
}

#[laravel::test(app = app)]
async fn paths_the_panel_never_issued_are_rejected(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let public = storage::fake("public")?;
    public.put("covers/someone-elses.png", b"x".to_vec()).await?;
    storage::fake("local")?.put("secret.txt", b"x".to_vec()).await?;

    for forged in [
        "../../etc/passwd",
        "/etc/passwd",
        "secret.txt",
        "upload:not-a-real-token",
        "admin-uploads/tmp/anything.png",
    ] {
        let response = submit(&app, json!({ "cover": forged })).await;
        response.assert_status(422);
        assert!(
            response.json()["errors"]["cover"][0]
                .as_str()
                .unwrap()
                .contains("not uploaded"),
            "{forged}"
        );
    }

    let list = submit(&app, json!({ "documents": ["docs/a.pdf", "docs/b.pdf", "docs/c.pdf"] })).await;
    list.assert_status(422);
    Ok(())
}

#[laravel::test(app = app)]
async fn a_token_cannot_be_used_twice(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _public = storage::fake("public")?;
    let token = token(&app, Attachment::fake_image("cover.png", 8, 8)).await;
    submit(&app, json!({ "cover": token })).await.assert_ok();
    submit(&app, json!({ "cover": token })).await.assert_status(422);
    Ok(())
}

#[laravel::test(app = app)]
async fn discarding_a_token_deletes_its_file(app: Application) -> laravel::Result<()> {
    let local = storage::fake("local")?;
    let token = token(&app, Attachment::fake_image("cover.png", 8, 8)).await;
    let files: Vec<String> =
        laravel::stream::TryStreamExt::try_collect(storage::disk("local")?.all_files("admin-uploads")).await?;
    assert_eq!(files.len(), 1);
    local.assert_exists(&files[0]).await;

    app.delete("/admin/-/uploads")
        .header("Accept", "application/json")
        .json(json!({ "token": token }))
        .await
        .assert_ok();
    local.assert_missing(&files[0]).await;
    Ok(())
}

#[test]
fn rich_html_is_sanitised_to_the_toolbar() {
    let dirty = r#"<p onclick="steal()">Hi <strong>there</strong> <a href="javascript:alert(1)">x</a><script>alert(1)</script><img src=x onerror=alert(1)></p>"#;
    let clean = sanitize_html(dirty, &[EditorTool::Bold, EditorTool::Link]);
    assert!(
        !clean.contains("script") && !clean.contains("onclick") && !clean.contains("onerror"),
        "{clean}"
    );
    assert!(!clean.contains("javascript:") && !clean.contains("<img"), "{clean}");
    assert!(clean.contains("<strong>there</strong>"), "{clean}");

    let linked = sanitize_html(r#"<a href="https://example.com">ok</a>"#, &[EditorTool::Link]);
    assert!(
        linked.contains(r#"href="https://example.com""#) && linked.contains("noopener"),
        "{linked}"
    );

    let without_links = sanitize_html(r#"<a href="https://example.com">ok</a><em>e</em>"#, &[EditorTool::Bold]);
    assert!(
        !without_links.contains("<a") && !without_links.contains("<em>"),
        "{without_links}"
    );
}

#[laravel::test(app = app)]
async fn the_form_sanitises_rich_html_and_keeps_markdown_as_typed(app: Application) {
    let response = submit(
        &app,
        json!({ "body": "<p>Hi <script>alert(1)</script><strong>x</strong><u>u</u></p>", "notes": "# Title <b>raw</b>" }),
    )
    .await;
    response.assert_ok();
    let saved = response.json();
    assert_eq!(saved["body"], "<p>Hi <strong>x</strong>u</p>");
    assert_eq!(saved["notes"], "# Title <b>raw</b>");
}

#[test]
fn schemas_describe_the_fields() {
    let schema = serde_json::to_value(form()).unwrap();
    let fields = schema["fields"].as_array().unwrap();
    assert_eq!(fields[0]["type"], "image-upload");
    assert_eq!(fields[0]["props"]["maxSize"], 64);
    assert_eq!(fields[0]["props"]["directory"], "covers");
    assert_eq!(fields[0]["props"]["visibility"], "public");
    assert_eq!(fields[0]["props"]["acceptedTypes"], json!(["image/*"]));
    assert_eq!(fields[0]["props"]["imagePreview"], true);
    assert_eq!(fields[1]["type"], "file-upload");
    assert_eq!(fields[1]["props"]["multiple"], true);
    assert_eq!(fields[1]["props"]["maxFiles"], 2);
    assert_eq!(fields[1]["props"]["visibility"], "private");
    assert_eq!(fields[1]["default"], json!([]));
    assert_eq!(fields[2]["type"], "rich-editor");
    assert_eq!(fields[2]["props"]["toolbar"], json!(["bold", "italic", "bulletList"]));
    assert_eq!(fields[3]["type"], "markdown-editor");

    let private = serde_json::to_value(laravel_admin::Field::from(
        ImageUpload::make("avatar")
            .visibility(Visibility::Private)
            .reorderable(),
    ))
    .unwrap();
    assert_eq!(private["props"]["visibility"], "private");
    assert_eq!(private["props"]["reorderable"], true);
}

fn roomy() -> Application {
    let configure: ApplicationBuilder = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("SESSION_DRIVER", "memory"), ("INERTIA_SSR", "false")])
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| {
                panel.path("/admin").guest().max_upload_size(32)
            }));
        });
    configure.create()
}

#[laravel::test(app = app)]
async fn uploads_over_the_framework_limit_are_refused_by_default(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    upload(&app, Attachment::fake("big.pdf", 17_000), &[])
        .await
        .assert_status(413);
    Ok(())
}

#[laravel::test(app = roomy)]
async fn the_panel_can_raise_the_upload_limit(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    upload(&app, Attachment::fake("big.pdf", 17_000), &[]).await.assert_ok();
    Ok(())
}

#[laravel::test(app = app)]
async fn a_temporary_file_that_fails_the_save_check_is_deleted(app: Application) -> laravel::Result<()> {
    let local = storage::fake("local")?;
    let _public = storage::fake("public")?;
    let large = token(&app, Attachment::fake("cover.png", 100)).await;
    let files: Vec<String> =
        laravel::stream::TryStreamExt::try_collect(storage::disk("local")?.all_files("admin-uploads")).await?;
    assert_eq!(files.len(), 1);
    submit(&app, json!({ "cover": large })).await.assert_status(422);
    local.assert_missing(&files[0]).await;
    Ok(())
}

#[laravel::test(app = app)]
async fn expired_temporary_uploads_are_pruned(app: Application) -> laravel::Result<()> {
    let local = storage::fake("local")?;
    token(&app, Attachment::fake_image("cover.png", 8, 8)).await;
    prune_uploads(std::time::Duration::from_secs(3600)).await?;
    let files: Vec<String> =
        laravel::stream::TryStreamExt::try_collect(storage::disk("local")?.all_files("admin-uploads")).await?;
    assert_eq!(files.len(), 1);
    prune_uploads(std::time::Duration::ZERO).await?;
    local.assert_missing(&files[0]).await;
    Ok(())
}

#[test]
fn removed_files_can_be_kept() {
    let field = serde_json::to_value(laravel_admin::Field::from(
        FileUpload::make("docs").keep_removed_files(),
    ))
    .unwrap();
    assert_eq!(field["props"]["keepRemovedFiles"], true);
}
