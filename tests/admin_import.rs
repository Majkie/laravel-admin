use app::http::middleware::HandleInertiaRequests;
use app::models::{Author, Team, User};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{inertia, model, queue};
use laravel_admin::{
    Action, AdminServiceProvider, AdminUser, Form, ImportAction, ImportColumn, ImportJob, Resource, Table, TextColumn,
    TextInput,
};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

async fn upload(app: &Application, name: &str, data: &str) -> String {
    upload_as(app, None, name, data).await
}

async fn upload_as(app: &Application, user: Option<&User>, name: &str, data: &str) -> String {
    let request = app.post("/admin/-/uploads");
    let request = match user {
        Some(user) => request.acting_as(user),
        None => request,
    };
    let response = request
        .header("Accept", "application/json")
        .attach("file", Attachment::from_data(data.as_bytes().to_vec(), name))
        .await;
    response.assert_ok();
    response.json()["token"].as_str().unwrap().to_owned()
}

async fn import(app: &Application, url: &str, file: &str, data: Value) -> TestResponse {
    let mut body = json!({ "file": file });
    body.as_object_mut().unwrap().extend(data.as_object().unwrap().clone());
    app.post(format!("{url}/actions/import"))
        .from(url)
        .json(json!({ "data": body }))
        .follow_redirects()
        .await
}

async fn names() -> Vec<String> {
    let mut names: Vec<String> = Author::query()
        .get()
        .await
        .unwrap()
        .into_iter()
        .map(|author| author.name)
        .collect();
    names.sort();
    names
}

fn csv_rows(text: &str) -> Vec<Vec<String>> {
    csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(text.as_bytes())
        .records()
        .map(|record| record.unwrap().iter().map(str::to_owned).collect())
        .collect()
}

#[laravel::test]
async fn the_form_is_a_wizard_of_upload_mapping_and_review(app: Application) {
    let response = app.get("/admin/authors").await;
    let inertia = response.assert_inertia();
    let import = inertia
        .prop("table.headerActions")
        .and_then(Value::as_array)
        .and_then(|actions| actions.iter().find(|action| action["name"] == "import"))
        .cloned()
        .expect("an import action");
    assert_eq!(import["label"], "Import");
    assert_eq!(import["form"]["layout"][0]["type"], "wizard");
}

#[laravel::test]
async fn a_csv_is_imported_with_guessed_columns_and_failures_are_downloadable(app: Application) -> laravel::Result<()> {
    let _local = laravel::storage::fake("local")?;
    let user = User::factory().create().await?;
    let file = upload(
        &app,
        "authors.csv",
        "Name,E-mail,Notes\nAnn,ann@example.com,x\nBob,not-an-email,y\n,cy@example.com,z\nDee,dee@example.com,\n",
    )
    .await;

    app.post("/admin/authors/actions/import")
        .acting_as(&user)
        .from("/admin/authors")
        .json(json!({ "data": { "file": file, "map_name": "Name", "map_email": "E-mail" } }))
        .await
        .assert_redirect();

    assert_eq!(names().await, ["Ann", "Dee"]);

    let list = app.get("/admin/notifications").acting_as(&user).await;
    list.assert_json_path("data.0.title", "Import finished");
    assert!(
        list.json()["data"][0]["body"]
            .as_str()
            .unwrap()
            .contains("2 created, 0 updated, 2 failed")
    );
    let url = list.json()["data"][0]["actions"][0]["url"].as_str().unwrap().to_owned();
    let failures = app.get(&url).acting_as(&user).await;
    failures.assert_ok();
    let rows = csv_rows(&failures.text());
    assert_eq!(rows[0], vec!["Name", "E-mail", "Notes", "Row", "Error"]);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1][..2], ["Bob", "not-an-email"]);
    assert_eq!(rows[1][3], "3");
    assert!(rows[1][4].to_lowercase().contains("email"), "{}", rows[1][4]);
    assert_eq!(rows[2][1], "cy@example.com");
    assert!(!rows[2][4].is_empty());

    Ok(())
}

#[laravel::test]
async fn rows_can_update_existing_records_by_a_key_column(app: Application) -> laravel::Result<()> {
    let _local = laravel::storage::fake("local")?;
    let user = User::factory().create().await?;
    create!(Author {
        name: "Old name",
        email: "ann@example.com"
    })
    .await?;
    let file = upload(
        &app,
        "authors.csv",
        "Name,Email\nAnn Updated,ann@example.com\nBob,bob@example.com\n",
    )
    .await;

    app.post("/admin/authors/actions/import")
        .acting_as(&user)
        .from("/admin/authors")
        .json(json!({ "data": { "file": file, "map_name": "Name", "map_email": "Email", "update_existing": true } }))
        .await;

    assert_eq!(names().await, ["Ann Updated", "Bob"]);
    let list = app.get("/admin/notifications").acting_as(&user).await;
    assert!(
        list.json()["data"][0]["body"]
            .as_str()
            .unwrap()
            .contains("1 created, 1 updated, 0 failed")
    );

    Ok(())
}

#[laravel::test]
async fn without_the_update_option_a_duplicate_key_is_a_failed_row(app: Application) -> laravel::Result<()> {
    let _local = laravel::storage::fake("local")?;
    create!(Author {
        name: "Old name",
        email: "ann@example.com"
    })
    .await?;
    let file = upload(&app, "authors.csv", "Name,Email\nAnn Updated,ann@example.com\n").await;

    import(
        &app,
        "/admin/authors",
        &file,
        json!({ "map_name": "Name", "map_email": "Email", "update_existing": false }),
    )
    .await;

    assert_eq!(names().await, ["Old name"]);

    Ok(())
}

#[laravel::test]
async fn an_unmapped_required_column_is_rejected(app: Application) -> laravel::Result<()> {
    let _local = laravel::storage::fake("local")?;
    let file = upload(&app, "authors.csv", "Name,Email\nAnn,ann@example.com\n").await;

    app.post("/admin/authors/actions/import")
        .from("/admin/authors")
        .json(json!({ "data": { "file": file, "map_name": "Name" } }))
        .await
        .assert_status(422);

    assert!(names().await.is_empty());

    Ok(())
}

#[laravel::test]
async fn the_review_step_summarises_what_would_happen(app: Application) -> laravel::Result<()> {
    let _local = laravel::storage::fake("local")?;
    create!(Author {
        name: "Old",
        email: "ann@example.com"
    })
    .await?;
    let file = upload(
        &app,
        "authors.csv",
        "Name,Email\nAnn,ann@example.com\nBob,bob@example.com\nBad,nope\n",
    )
    .await;

    let answer = app
        .post("/admin/authors/actions/import/form-state")
        .header("Accept", "application/json")
        .json(json!({
            "state": { "file": file, "map_name": "Name", "map_email": "Email", "update_existing": true },
            "previous": {},
            "changed": ["map_email"],
        }))
        .await;
    answer.assert_ok();
    let text = answer.text();
    assert!(text.contains("3 rows found"), "{text}");
    assert!(text.contains("1 to create, 1 to update"), "{text}");
    assert!(text.contains("1 have errors"), "{text}");
    assert!(names().await == ["Old"]);

    Ok(())
}

#[laravel::test]
async fn the_mapping_selects_offer_the_headers_and_are_guessed_on_upload(app: Application) -> laravel::Result<()> {
    let _local = laravel::storage::fake("local")?;
    let file = upload(&app, "authors.csv", "Full Name,email\nAnn,ann@example.com\n").await;

    let answer = app
        .post("/admin/authors/actions/import/form-state")
        .header("Accept", "application/json")
        .json(json!({ "state": { "file": file }, "previous": {}, "changed": ["file"] }))
        .await;
    answer.assert_ok();
    let text = answer.text();
    assert!(text.contains("\"map_email\":\"email\""), "{text}");
    assert!(text.contains("Full Name"), "{text}");

    Ok(())
}

#[laravel::test]
async fn a_large_import_is_queued_in_chunks(app: Application) -> laravel::Result<()> {
    let _local = laravel::storage::fake("local")?;
    let queue = queue::fake();
    let file = upload(&app, "authors.csv", "Name,Email\nAnn,ann@example.com\n").await;

    import(
        &app,
        "/admin/authors",
        &file,
        json!({ "map_name": "Name", "map_email": "Email" }),
    )
    .await;

    queue.assert_pushed::<ImportJob>();
    assert!(names().await.is_empty());

    Ok(())
}

struct Guarded;

#[laravel::input(fills = Author)]
#[validate(anyone)]
struct GuardedInput {
    name: String,
    email: String,
}

impl Resource for Guarded {
    type Model = Author;
    type Input = GuardedInput;

    fn slug() -> String {
        "guarded".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required())
            .field(TextInput::make("email").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name")).header_actions([Action::from(
            ImportAction::make().columns([ImportColumn::make("name"), ImportColumn::make("email")]),
        )])
    }

    async fn can_create(_request: &laravel::http::Request) -> laravel::Result<bool> {
        Ok(false)
    }
}

fn guarded() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", "sync"),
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
                    .resource::<Guarded>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

#[laravel::test(app = guarded)]
async fn importing_needs_the_create_permission(app: Application) -> laravel::Result<()> {
    let _local = laravel::storage::fake("local")?;
    let user = User::factory().create().await?;
    let file = upload_as(&app, Some(&user), "authors.csv", "name,email\nAnn,ann@example.com\n").await;

    app.post("/admin/guarded/actions/import")
        .acting_as(&user)
        .from("/admin/guarded")
        .json(json!({ "data": { "file": file, "map_name": "name", "map_email": "email" } }))
        .await
        .assert_status(403);
    assert!(names().await.is_empty());

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn imports_create_and_update_only_inside_the_tenant(app: Application) -> laravel::Result<()> {
    let _local = laravel::storage::fake("local")?;
    let alice = User::factory().create().await?;
    let acme = create!(Team {
        name: "Acme",
        slug: "acme"
    })
    .await?;
    let globex = create!(Team {
        name: "Globex",
        slug: "globex"
    })
    .await?;
    acme.users().attach(&alice).await?;
    let theirs = create!(Author {
        name: "Theirs",
        email: "shared@example.com",
        team_id: globex.id
    })
    .await?;
    let file = {
        let response = app
            .post("/admin/acme/-/uploads")
            .acting_as(&alice)
            .header("Accept", "application/json")
            .attach(
                "file",
                Attachment::from_data(
                    b"Name,Email\nMine,shared@example.com\nNew,new@example.com\n".to_vec(),
                    "a.csv",
                ),
            )
            .await;
        response.assert_ok();
        response.json()["token"].as_str().unwrap().to_owned()
    };

    app.post("/admin/acme/authors/actions/import")
        .acting_as(&alice)
        .from("/admin/acme/authors")
        .json(json!({ "data": { "file": file, "map_name": "Name", "map_email": "Email", "update_existing": true } }))
        .await;

    let theirs = Author::find(theirs.id).await?.unwrap();
    assert_eq!(theirs.name, "Theirs");
    let acme_names: Vec<String> = Author::query()
        .filter(Author::team_id.eq(acme.id))
        .get()
        .await?
        .into_iter()
        .map(|author| author.name)
        .collect();
    assert_eq!(acme_names, ["New"]);

    Ok(())
}
