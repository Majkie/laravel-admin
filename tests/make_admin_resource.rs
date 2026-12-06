use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use app::models::Product;
use laravel::testing::prelude::*;

fn project(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("laravel-admin-generator-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src/admin")).unwrap();
    fs::create_dir_all(root.join("database")).unwrap();
    copy(Path::new("src/models"), &root.join("src/models"));
    copy(Path::new("database/migrations"), &root.join("database/migrations"));
    fs::write(root.join("rustfmt.toml"), "max_width = 120\n").unwrap();
    fs::write(
        root.join("src/admin/mod.rs"),
        "mod authors;\nmod tags;\n\npub use authors::{AuthorInput, AuthorResource};\npub use tags::{TagInput, TagResource};\n",
    )
    .unwrap();
    root
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

fn is_formatted(path: &Path) -> bool {
    Command::new("rustfmt")
        .args(["--check", "--edition", "2024", "--config", "max_width=120"])
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

#[laravel::test]
async fn it_generates_a_resource_from_the_models_columns(app: Application) {
    let root = project("resource");
    let root_arg = root.to_str().unwrap();

    app.command_args(["make:admin-resource", "Product", "--view", "--root", root_arg])
        .await
        .assert_successful()
        .assert_output_contains(".resource::<ProductResource>()");

    let source = fs::read_to_string(root.join("src/admin/products.rs")).unwrap();
    for expected in [
        "#[laravel::input(fills = Product)]",
        "pub is_active: Sometimes<bool>,",
        "pub price: Decimal,",
        "pub released_on: Option<civil::Date>,",
        "pub available_at: Option<Timestamp>,",
        "TextInput::make(\"name\").required().max_length(120)",
        "TextInput::make(\"website\").url().max_length(255)",
        "Textarea::make(\"description\")",
        "NumberInput::make(\"stock\").integer().required()",
        "Toggle::make(\"is_active\")",
        "Select::make(\"status\").required().options(STATUS_OPTIONS)",
        "DatePicker::make(\"released_on\")",
        "DateTimePicker::make(\"available_at\")",
        "KeyValue::make(\"specs\")",
        "ColorPicker::make(\"color\")",
        "ImageUpload::make(\"photo_path\")",
        ".relationship::<Author>(\"name\")",
        "TextColumn::make(\"name\").sortable().searchable()",
        "ToggleColumn::make(\"is_active\")",
        "BadgeColumn::make(\"status\")",
        "ColorColumn::make(\"color\")",
        "ImageColumn::make(\"photo_path\")",
        "DateColumn::make(\"released_on\")",
        "fn has_view() -> bool",
        "fn infolist(infolist: Infolist) -> Infolist",
        "fn scoped_to_tenant() -> bool",
    ] {
        assert!(source.contains(expected), "missing `{expected}` in:\n{source}");
    }
    assert!(!source.contains("//"));
    assert!(!source.contains("created_at\").required"));
    assert!(!source.contains("make(\"id\")") || source.contains("make(\"id\").label(\"ID\")"));
    assert!(is_formatted(&root.join("src/admin/products.rs")));

    let admin = fs::read_to_string(root.join("src/admin/mod.rs")).unwrap();
    assert_eq!(
        admin,
        "mod authors;\nmod products;\nmod tags;\n\npub use authors::{AuthorInput, AuthorResource};\npub use products::{ProductInput, ProductResource};\npub use tags::{TagInput, TagResource};\n"
    );

    app.command_args(["make:admin-resource", "Product", "--root", root_arg])
        .await
        .assert_failed()
        .assert_error_output_contains("already exists");
    app.command_args(["make:admin-resource", "Product", "--force", "--root", root_arg])
        .await
        .assert_successful();
    app.command_args(["make:admin-resource", "Nothing", "--root", root_arg])
        .await
        .assert_failed();

    let _ = fs::remove_dir_all(root);
}

#[laravel::test]
async fn it_prints_a_dry_run_without_writing_and_omits_the_view_by_default(app: Application) {
    let root = project("dry-run");

    app.command_args([
        "make:admin-resource",
        "Tag",
        "--dry-run",
        "--root",
        root.to_str().unwrap(),
    ])
    .await
    .assert_successful()
    .assert_output_contains("pub struct TagResource;")
    .assert_output_contains("ColorPicker::make(\"color\")")
    .assert_output_contains("TextColumn::make(\"name\").sortable().searchable()")
    .assert_output_missing("fn has_view")
    .assert_output_missing("team_id\").required");

    assert!(!root.join("src/admin/tags.rs").exists());
    let _ = fs::remove_dir_all(root);
}

#[laravel::test]
async fn it_generates_pages_and_widgets(app: Application) {
    let root = project("scaffolds");
    let root_arg = root.to_str().unwrap();

    app.command_args(["make:admin-page", "Billing", "--root", root_arg])
        .await
        .assert_successful()
        .assert_output_contains(".page::<Billing>()");
    let page = fs::read_to_string(root.join("src/admin/billing.rs")).unwrap();
    assert!(page.contains("impl Page for Billing"));
    assert!(page.contains("\"admin/Billing\""));
    assert!(root.join("resources/js/pages/admin/Billing.tsx").exists());
    assert!(is_formatted(&root.join("src/admin/billing.rs")));

    app.command_args(["make:admin-widget", "Revenue", "--root", root_arg])
        .await
        .assert_successful()
        .assert_output_contains(".widget(revenue_widget())");
    assert!(
        fs::read_to_string(root.join("src/admin/revenue_widget.rs"))
            .unwrap()
            .contains("pub fn revenue_widget() -> LazyWidget")
    );

    let admin = fs::read_to_string(root.join("src/admin/mod.rs")).unwrap();
    assert!(admin.contains("mod billing;\n"));
    assert!(admin.contains("pub use revenue_widget::revenue_widget;"));
    let _ = fs::remove_dir_all(root);
}

#[laravel::test]
async fn the_generated_product_resource_lists_and_creates_products(app: Application) -> laravel::Result<()> {
    let response = app.get("/admin/products").await;
    response.assert_ok();
    assert_eq!(response.assert_inertia().page().component, "admin/resources/Index");

    let response = app.get("/admin/products/create").await;
    response.assert_ok();

    app.post("/admin/products")
        .form([
            ("name", "Desk"),
            ("sku", "DESK-1"),
            ("price", "129.50"),
            ("stock", "4"),
            ("status", "draft"),
        ])
        .await
        .assert_redirect();

    assert_eq!(Product::query().count().await?, 1);

    let response = app.get("/admin/products").await;
    response.assert_ok();
    Ok(())
}
