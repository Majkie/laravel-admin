use std::io::Cursor;

use app::http::middleware::HandleInertiaRequests;
use app::models::{Author, User};
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use laravel::model::create;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{inertia, model, queue};
use laravel_admin::{
    Action, AdminServiceProvider, AdminUser, ExportAction, ExportBulkAction, ExportJob, Form, Resource, Table,
    TextColumn, TextInput,
};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

async fn author(name: &str, email: &str) -> laravel::Result<Author> {
    create!(Author { name, email }).await
}

fn download_url(response: &TestResponse) -> String {
    response
        .assert_inertia()
        .page()
        .flash
        .get("download")
        .and_then(Value::as_str)
        .expect("a download link")
        .to_owned()
}

fn csv_rows(text: &str) -> Vec<Vec<String>> {
    csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(text.as_bytes())
        .records()
        .map(|record| record.unwrap().iter().map(str::to_owned).collect())
        .collect()
}

async fn export(app: &Application, action: &str, body: Value) -> TestResponse {
    app.post(format!("/admin/authors/actions/{action}"))
        .from("/admin/authors")
        .json(body)
        .follow_redirects()
        .await
}

#[laravel::test]
async fn a_csv_export_has_the_chosen_columns_and_everything_the_filters_match(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    author("Ann", "ann@example.com").await?;
    author("Bob", "bob@example.com").await?;
    author("Abe", "abe@example.com").await?;

    let response = export(
        &app,
        "export",
        json!({
            "data": { "format": "csv", "columns": ["name", "email"] },
            "query": { "search": "ab" },
            "sort": "name",
        }),
    )
    .await;
    let url = download_url(&response);
    let file = app.get(&url).await;
    file.assert_ok().assert_header_contains("content-type", "text/csv");
    assert_eq!(
        csv_rows(&file.text()),
        vec![vec!["Name", "Email"], vec!["Abe", "abe@example.com"]]
    );

    let everything = export(
        &app,
        "export",
        json!({ "data": { "format": "csv", "columns": ["name"] }, "sort": "-name" }),
    )
    .await;
    let rows = csv_rows(&app.get(download_url(&everything)).await.text());
    assert_eq!(rows, vec![vec!["Name"], vec!["Bob"], vec!["Ann"], vec!["Abe"]]);

    Ok(())
}

#[laravel::test]
async fn the_default_export_leaves_out_columns_that_are_not_exportable(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    author("Ann", "ann@example.com").await?;

    let response = export(&app, "export", json!({ "data": { "format": "csv", "columns": [] } })).await;
    let rows = csv_rows(&app.get(download_url(&response)).await.text());
    assert_eq!(rows[0], vec!["ID", "Name", "Email", "Posts"]);

    Ok(())
}

#[laravel::test]
async fn exports_skip_trashed_rows_unless_the_filter_asks_for_them(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let ann = author("Ann", "ann@example.com").await?;
    author("Bob", "bob@example.com").await?;
    app.post("/admin/authors/actions/delete")
        .from("/admin/authors")
        .json(json!({ "keys": [ann.id] }))
        .await;

    let body = |filters: Value| json!({ "data": { "format": "csv", "columns": ["name"] }, "query": { "filters": filters }, "sort": "name" });
    let plain = export(&app, "export", body(json!({}))).await;
    assert_eq!(
        csv_rows(&app.get(download_url(&plain)).await.text()),
        vec![vec!["Name"], vec!["Bob"]]
    );
    let only = export(&app, "export", body(json!({ "trashed": "only" }))).await;
    assert_eq!(
        csv_rows(&app.get(download_url(&only)).await.text()),
        vec![vec!["Name"], vec!["Ann"]]
    );

    Ok(())
}

#[laravel::test]
async fn the_bulk_export_writes_only_the_selected_rows(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let ann = author("Ann", "ann@example.com").await?;
    author("Bob", "bob@example.com").await?;
    let cy = author("Cy", "cy@example.com").await?;

    let response = export(
        &app,
        "export_bulk",
        json!({ "keys": [ann.id, cy.id], "data": { "format": "csv", "columns": ["name"] }, "sort": "name" }),
    )
    .await;
    assert_eq!(
        csv_rows(&app.get(download_url(&response)).await.text()),
        vec![vec!["Name"], vec!["Ann"], vec!["Cy"]]
    );

    Ok(())
}

#[laravel::test]
async fn spreadsheet_formulas_are_neutralised_in_csv_and_xlsx(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    author("=HYPERLINK(\"http://evil\")", "a@example.com").await?;
    author("+1+1", "b@example.com").await?;
    author("-2", "c@example.com").await?;
    author("@SUM(A1)", "d@example.com").await?;

    let response = export(
        &app,
        "export",
        json!({ "data": { "format": "csv", "columns": ["name"] }, "sort": "id" }),
    )
    .await;
    let rows = csv_rows(&app.get(download_url(&response)).await.text());
    let names: Vec<&str> = rows.iter().skip(1).map(|row| row[0].as_str()).collect();
    assert_eq!(names, ["'=HYPERLINK(\"http://evil\")", "'+1+1", "'-2", "'@SUM(A1)"]);

    let response = export(
        &app,
        "export",
        json!({ "data": { "format": "xlsx", "columns": ["name"] }, "sort": "id" }),
    )
    .await;
    download_url(&response);
    let sheet = latest_xlsx().await;
    let cells: Vec<String> = sheet.rows().skip(1).map(|row| row[0].to_string()).collect();
    assert!(
        cells.iter().all(|cell| !cell.starts_with(['=', '+', '-', '@'])),
        "{cells:?}"
    );

    Ok(())
}

async fn latest_xlsx() -> calamine::Range<Data> {
    let disk = storage::disk("local").unwrap();
    let files: Vec<String> = storage::files("admin-downloads").unwrap().try_collect().await.unwrap();
    let path = files
        .into_iter()
        .rfind(|path| path.ends_with(".xlsx"))
        .expect("an xlsx file");
    let bytes = disk.get(&path).await.unwrap();
    let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes.to_vec())).unwrap();
    workbook.worksheet_range_at(0).unwrap().unwrap()
}

#[laravel::test]
async fn an_xlsx_export_can_be_read_back(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    author("Ann", "ann@example.com").await?;
    author("Bob", "bob@example.com").await?;

    let response = export(
        &app,
        "export",
        json!({ "data": { "format": "xlsx", "columns": ["name", "email"] }, "sort": "name" }),
    )
    .await;
    let url = download_url(&response);
    app.get(&url)
        .await
        .assert_ok()
        .assert_header_contains("content-type", "spreadsheetml");

    let sheet = latest_xlsx().await;
    let rows: Vec<Vec<String>> = sheet
        .rows()
        .map(|row| row.iter().map(ToString::to_string).collect())
        .collect();
    assert_eq!(
        rows,
        vec![
            vec!["Name", "Email"],
            vec!["Ann", "ann@example.com"],
            vec!["Bob", "bob@example.com"]
        ]
    );

    Ok(())
}

#[laravel::test]
async fn a_download_link_only_works_for_the_user_it_was_made_for(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let alice = User::factory().create().await?;
    let bob = User::factory().create().await?;
    author("Ann", "ann@example.com").await?;

    let response = app
        .post("/admin/authors/actions/export")
        .acting_as(&alice)
        .from("/admin/authors")
        .json(json!({ "data": { "format": "csv", "columns": ["name"] } }))
        .follow_redirects()
        .await;
    let url = download_url(&response);

    app.get(&url).acting_as(&alice).await.assert_ok();
    app.get(&url).acting_as(&bob).await.assert_status(403);
    app.get(&url).await.assert_status(403);
    app.get(format!("{}x", url)).acting_as(&alice).await.assert_status(403);

    Ok(())
}

struct Exports;

#[laravel::input(fills = Author)]
#[validate(anyone)]
struct ExportsInput {
    name: String,
    email: String,
}

impl Resource for Exports {
    type Model = Author;
    type Input = ExportsInput;

    fn slug() -> String {
        "exports".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required())
            .field(TextInput::make("email").required())
    }

    fn table(table: Table) -> Table {
        table
            .column(
                TextColumn::make("name")
                    .sortable()
                    .export_using(|value| value.as_str().unwrap_or_default().to_uppercase()),
            )
            .column(TextColumn::make("email").exportable(false))
            .header_actions([Action::from(ExportAction::make().queue_above(1).file_name("people"))])
            .bulk_actions([Action::from(ExportBulkAction::make())])
    }
}

fn queued(queue_connection: &'static str) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", queue_connection),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| {
                panel
                    .user(|request| async move {
                        let user: Option<User> = request.user().await?;
                        Ok(user.map(|user| AdminUser::new(user.name).id(user.id)))
                    })
                    .database_notifications()
                    .resource::<Exports>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

fn sync() -> Application {
    queued("sync")
}

fn deferred() -> Application {
    queued("database")
}

#[laravel::test(app = deferred)]
async fn a_large_export_is_queued_instead_of_generated_inline(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let user = User::factory().create().await?;
    author("Ann", "ann@example.com").await?;
    author("Bob", "bob@example.com").await?;

    let response = app
        .post("/admin/exports/actions/export")
        .acting_as(&user)
        .from("/admin/exports")
        .json(json!({ "data": { "format": "csv", "columns": ["name"] } }))
        .follow_redirects()
        .await;

    queue.assert_pushed::<ExportJob>();
    assert!(response.assert_inertia().page().flash.get("download").is_none());

    Ok(())
}

#[laravel::test(app = sync)]
async fn the_queued_export_notifies_the_user_with_a_download_link(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let user = User::factory().create().await?;
    author("Ann", "ann@example.com").await?;
    author("Bob", "bob@example.com").await?;

    app.post("/admin/exports/actions/export")
        .acting_as(&user)
        .from("/admin/exports")
        .json(json!({ "data": { "format": "csv", "columns": ["name"] }, "sort": "name" }))
        .await;

    let list = app.get("/admin/notifications").acting_as(&user).await;
    list.assert_ok().assert_json_path("data.0.title", "Export ready");
    let url = list.json()["data"][0]["actions"][0]["url"].as_str().unwrap().to_owned();
    let file = app.get(&url).acting_as(&user).await;
    file.assert_ok().assert_download("people.csv");
    assert_eq!(csv_rows(&file.text()), vec![vec!["Name"], vec!["ANN"], vec!["BOB"]]);

    Ok(())
}
