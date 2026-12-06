use app::models::{Author, Team, User};
use laravel::http::Request;
use laravel::model::create;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{
    AdminServiceProvider, AdminUser, DeleteAction, DeleteBulkAction, FileUpload, ForceDeleteAction,
    ForceDeleteBulkAction, Form, Resource, RestoreAction, RestoreBulkAction, Table, TextColumn, TextInput,
    TrashedFilter,
};
use serde_json::{Value, json};

use app::http::middleware::HandleInertiaRequests;

laravel::db::migrations!(fn migrations = "database/migrations");

async fn author(name: &str) -> laravel::Result<Author> {
    create!(Author {
        name,
        email: format!("{}@example.com", name.to_lowercase()),
    })
    .await
}

fn names(response: &TestResponse) -> Vec<String> {
    let mut names: Vec<String> = response
        .assert_inertia()
        .prop("table.rows.data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|row| row["values"]["name"].as_str().unwrap_or_default().to_owned())
        .collect();
    names.sort();
    names
}

async fn deleted(id: i64) -> bool {
    Author::find(id).await.unwrap().unwrap().deleted_at.is_some()
}

#[laravel::test]
async fn deleting_a_row_trashes_it_and_the_default_list_hides_it(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    author("Bob").await?;

    app.post("/admin/authors/actions/delete")
        .from("/admin/authors")
        .json(json!({ "keys": [ann.id] }))
        .follow_redirects()
        .await;

    assert!(deleted(ann.id).await);
    assert_eq!(names(&app.get("/admin/authors").await), ["Bob"]);

    Ok(())
}

#[laravel::test]
async fn the_trashed_filter_shows_with_and_only_trashed(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    author("Bob").await?;
    app.post("/admin/authors/actions/delete")
        .from("/admin/authors")
        .json(json!({ "keys": [ann.id] }))
        .await;

    assert_eq!(
        names(&app.get("/admin/authors?filters[trashed]=with").await),
        ["Ann", "Bob"]
    );
    let only = app.get("/admin/authors?filters[trashed]=only").await;
    assert_eq!(names(&only), ["Ann"]);
    only.assert_inertia().equals("table.rows.data.0.trashed", true);

    Ok(())
}

#[laravel::test]
async fn restoring_brings_the_row_back(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    for key in [ann.id, bob.id] {
        app.post("/admin/authors/actions/delete")
            .from("/admin/authors")
            .json(json!({ "keys": [key] }))
            .await;
    }

    app.post("/admin/authors/actions/restore")
        .from("/admin/authors")
        .json(json!({ "keys": [ann.id] }))
        .await;
    assert!(!deleted(ann.id).await);
    assert!(deleted(bob.id).await);

    app.post("/admin/authors/actions/restore_bulk")
        .from("/admin/authors")
        .json(json!({ "keys": [bob.id] }))
        .await;
    assert!(!deleted(bob.id).await);
    assert_eq!(names(&app.get("/admin/authors").await), ["Ann", "Bob"]);

    Ok(())
}

#[laravel::test]
async fn restore_ignores_rows_that_are_not_trashed(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;

    app.post("/admin/authors/actions/force_delete")
        .from("/admin/authors")
        .json(json!({ "keys": [ann.id] }))
        .await;

    app.assert_database_count("authors", 1).await;

    Ok(())
}

#[laravel::test]
async fn force_deleting_removes_trashed_rows_for_good(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    let cy = author("Cy").await?;
    for key in [ann.id, bob.id] {
        app.post("/admin/authors/actions/delete")
            .from("/admin/authors")
            .json(json!({ "keys": [key] }))
            .await;
    }

    app.post("/admin/authors/actions/force_delete")
        .from("/admin/authors")
        .json(json!({ "keys": [ann.id] }))
        .await;
    app.assert_database_count("authors", 2).await;

    app.post("/admin/authors/actions/force_delete_bulk")
        .from("/admin/authors")
        .json(json!({ "keys": [bob.id, cy.id] }))
        .await;
    app.assert_database_count("authors", 1).await;
    assert!(Author::find(cy.id).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn force_delete_is_flagged_destructive(app: Application) {
    let table = app.get("/admin/authors").await;
    let inertia = table.assert_inertia();
    let actions = inertia
        .prop("table.actions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap();
    let force = actions.iter().find(|action| action["name"] == "force_delete").unwrap();
    assert_eq!(force["color"], "red");
    assert!(force["confirmation"].is_object());
}

#[laravel::test]
async fn a_trashed_record_cannot_be_edited_and_shows_a_banner(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    app.post("/admin/authors/actions/delete")
        .from("/admin/authors")
        .json(json!({ "keys": [ann.id] }))
        .await;

    app.get(format!("/admin/authors/{}/edit", ann.id))
        .await
        .assert_inertia()
        .equals("trashed.key", ann.id.to_string())
        .equals("trashed.canRestore", true)
        .equals("trashed.canForceDelete", true)
        .equals("trashed.actionsUrl", "/admin/authors/actions")
        .equals("deleteUrl", Value::Null);

    app.put(format!("/admin/authors/{}", ann.id))
        .json(json!({ "name": "Changed", "email": "ann@example.com" }))
        .await
        .assert_status(403);

    author("Bob").await?;
    app.get("/admin/authors")
        .await
        .assert_inertia()
        .missing("table.rows.data.0.trashed");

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
        table
            .column(TextColumn::make("name"))
            .filter(TrashedFilter::make())
            .actions([RestoreAction::make(), ForceDeleteAction::make()])
            .bulk_actions([RestoreBulkAction::make(), ForceDeleteBulkAction::make()])
    }

    async fn can_restore(_request: &Request, _author: &Author) -> laravel::Result<bool> {
        Ok(false)
    }

    async fn can_force_delete(_request: &Request, author: &Author) -> laravel::Result<bool> {
        Ok(author.name != "Protected")
    }
}

fn guarded() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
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
async fn policies_guard_restore_and_force_delete(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let secret = author("Protected").await?;
    let other = author("Other").await?;
    let now = laravel::time::Timestamp::now();
    for model in [&secret, &other] {
        Author::query()
            .filter(Author::id.eq(model.id))
            .update_values(laravel::db::Values::new().set("deleted_at", laravel::db::Value::Timestamp(Some(now))))
            .await?;
    }

    app.post("/admin/guarded/actions/restore")
        .acting_as(&user)
        .from("/admin/guarded")
        .json(json!({ "keys": [other.id] }))
        .await;
    assert!(deleted(other.id).await);

    app.post("/admin/guarded/actions/force_delete")
        .acting_as(&user)
        .from("/admin/guarded")
        .json(json!({ "keys": [secret.id] }))
        .await;
    assert!(Author::find(secret.id).await?.is_some());

    app.post("/admin/guarded/actions/force_delete")
        .acting_as(&user)
        .from("/admin/guarded")
        .json(json!({ "keys": [other.id] }))
        .await;
    assert!(Author::find(other.id).await?.is_none());

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn trashing_and_restoring_stay_inside_the_tenant(app: Application) -> laravel::Result<()> {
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
    let mine = create!(Author {
        name: "Mine",
        email: "mine@acme.test",
        team_id: acme.id
    })
    .await?;
    let theirs = create!(Author {
        name: "Theirs",
        email: "theirs@globex.test",
        team_id: globex.id
    })
    .await?;

    for keys in [[mine.id], [theirs.id]] {
        app.post("/admin/acme/authors/actions/delete")
            .acting_as(&alice)
            .from("/admin/acme/authors")
            .json(json!({ "keys": keys }))
            .await;
    }
    assert!(deleted(mine.id).await);
    assert!(!deleted(theirs.id).await);

    let now = laravel::time::Timestamp::now();
    Author::query()
        .filter(Author::id.eq(theirs.id))
        .update_values(laravel::db::Values::new().set("deleted_at", laravel::db::Value::Timestamp(Some(now))))
        .await?;
    for keys in [[mine.id], [theirs.id]] {
        app.post("/admin/acme/authors/actions/restore_bulk")
            .acting_as(&alice)
            .from("/admin/acme/authors")
            .json(json!({ "keys": keys }))
            .await;
    }
    assert!(!deleted(mine.id).await);
    assert!(deleted(theirs.id).await);

    app.post("/admin/acme/authors/actions/force_delete_bulk")
        .acting_as(&alice)
        .from("/admin/acme/authors")
        .json(json!({ "keys": [theirs.id] }))
        .await;
    assert!(Author::find(theirs.id).await?.is_some());

    let only = app
        .get("/admin/acme/authors?filters[trashed]=only")
        .acting_as(&alice)
        .await;
    assert!(names(&only).is_empty());

    Ok(())
}

struct Files;

impl Resource for Files {
    type Model = Author;
    type Input = GuardedInput;

    fn slug() -> String {
        "files".into()
    }

    fn form(form: Form) -> Form {
        form.field(FileUpload::make("name").disk("public").directory("author-files"))
            .field(TextInput::make("email").required())
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("name"))
            .filter(TrashedFilter::make())
            .action(DeleteAction::make())
            .action(RestoreAction::make())
            .action(ForceDeleteAction::make())
            .bulk_action(DeleteBulkAction::make())
            .bulk_action(ForceDeleteBulkAction::make())
    }
}

fn files() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| panel.guest().resource::<Files>()));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

async fn stored(name: &str) -> laravel::Result<Author> {
    let path = format!("author-files/{name}.txt");
    storage::disk("public")?.put(&path, "data").await?;
    author(&path).await
}

#[laravel::test(app = files)]
async fn trashing_keeps_uploaded_files_and_force_deleting_removes_them(app: Application) -> laravel::Result<()> {
    let public = storage::fake("public")?;
    let one = stored("one").await?;
    let two = stored("two").await?;
    let three = stored("three").await?;

    app.post("/admin/files/actions/delete")
        .json(json!({ "keys": [one.id] }))
        .await;
    app.post("/admin/files/actions/delete_bulk")
        .json(json!({ "keys": [two.id, three.id] }))
        .await;
    for author in [&one, &two, &three] {
        assert!(deleted(author.id).await);
        public.assert_exists(&author.name).await;
    }

    app.post("/admin/files/actions/restore")
        .json(json!({ "keys": [one.id] }))
        .await;
    public.assert_exists(&one.name).await;

    app.post("/admin/files/actions/delete")
        .json(json!({ "keys": [one.id] }))
        .await;
    app.post("/admin/files/actions/force_delete")
        .json(json!({ "keys": [one.id] }))
        .await;
    public.assert_missing(&one.name).await;
    public.assert_exists(&two.name).await;

    app.post("/admin/files/actions/force_delete_bulk")
        .json(json!({ "keys": [two.id, three.id] }))
        .await;
    public.assert_missing(&two.name).await;
    public.assert_missing(&three.name).await;

    Ok(())
}
