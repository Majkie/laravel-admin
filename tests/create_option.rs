use app::http::middleware::HandleInertiaRequests;
use app::models::{Author, Post, Team, User};
use laravel::auth::policy;
use laravel::http::Request;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, Form, Resource, Select, Table, TextColumn, TextInput, field};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

struct Roles;

#[policy]
impl Roles {
    pub fn create(user: &User) -> bool {
        user.name != "Reader"
    }
}

struct Authors;

#[laravel::input(fills = Author)]
#[validate(anyone)]
struct AuthorInput {
    name: String,
    email: String,
    team_id: Sometimes<i64>,
}

impl Resource for Authors {
    type Model = Author;
    type Input = AuthorInput;

    async fn can_create(request: &Request) -> laravel::Result<bool> {
        request.can(Roles::create, ()).await
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required().max_length(50))
            .field(TextInput::make("email").required().email())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }
}

struct Posts;

#[laravel::input(fills = Post)]
#[validate(anyone)]
struct PostInput {
    title: String,
}

impl Resource for Posts {
    type Model = Post;
    type Input = PostInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required())
            .field(
                Select::make("author_id")
                    .label("Author")
                    .relationship::<Author>("name")
                    .create_option_resource::<Authors>(),
            )
            .field(
                Select::make("reviewer_id")
                    .label("Reviewer")
                    .relationship::<Author>("name")
                    .create_option_label("New reviewer")
                    .create_option_form(|form| {
                        form.field(TextInput::make("name").required()).field(
                            TextInput::make("reason")
                                .visible_when(field("name").eq("Vip"))
                                .required_when(field("name").eq("Vip")),
                        )
                    })
                    .create_option_using(|state| async move {
                        let name = state.string("name");
                        let email = format!("{}@reviewers.test", name.to_lowercase());
                        create!(Author { name, email }).await
                    })
                    .create_option_authorize(|request| {
                        Box::pin(async move { Ok(request.header("x-allow").is_some()) })
                    }),
            )
            .field(Select::make("editor_id").label("Editor").relationship::<Author>("name"))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title"))
    }
}

fn create_app() -> Application {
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
            providers.add(AdminServiceProvider::new(|panel| panel.guest().resource::<Posts>()));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

async fn user(name: &str) -> laravel::Result<User> {
    create!(User {
        name,
        email: format!("{}@example.com", name.to_lowercase()),
        password: "password",
    })
    .await
}

fn field_props(response: &laravel::testing::TestResponse, name: &str) -> Value {
    let form = response.assert_inertia().prop("form").cloned().unwrap();
    form["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|field| field["name"] == name)
        .unwrap()["props"]
        .clone()
}

#[laravel::test(app = create_app)]
async fn the_form_offers_the_dialog_on_fields_that_have_one(app: Application) -> laravel::Result<()> {
    let admin = user("Admin").await?;
    let response = app.get("/admin/posts/create").acting_as(&admin).await;
    response.assert_ok();

    let author = field_props(&response, "author_id");
    assert_eq!(author["createOption"]["url"], "/admin/posts/create-option/author_id");
    assert_eq!(author["createOption"]["label"], "Create author");
    assert_eq!(author["createOption"]["form"]["fields"][0]["name"], "name");
    assert_eq!(author["createOption"]["form"]["fields"][1]["name"], "email");
    assert_eq!(
        author["createOption"]["form"]["stateUrl"],
        "/admin/posts/create-option/author_id/form-state"
    );

    let reviewer = field_props(&response, "reviewer_id");
    assert_eq!(reviewer["createOption"]["label"], "New reviewer");
    assert_eq!(reviewer["createOption"]["form"]["fields"][1]["name"], "reason");

    assert!(field_props(&response, "editor_id").get("createOption").is_none());
    Ok(())
}

#[laravel::test(app = create_app)]
async fn creating_an_option_saves_the_row_and_returns_it_as_a_choice(app: Application) -> laravel::Result<()> {
    let admin = user("Admin").await?;
    let answer = app
        .post("/admin/posts/create-option/author_id")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "name": "Ann", "email": "ann@example.com" }))
        .await;
    answer.assert_ok();
    let author = Author::query().first().await?.unwrap();
    assert_eq!(
        answer.json(),
        json!({ "option": { "value": author.id, "label": "Ann" } })
    );
    app.assert_database_has("authors", json!({ "name": "Ann", "email": "ann@example.com" }))
        .await;
    app.assert_database_count("authors", 1).await;

    let found = app
        .get("/admin/posts/options/author_id")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await
        .json();
    assert_eq!(found["options"], json!([{ "value": author.id, "label": "Ann" }]));
    Ok(())
}

#[laravel::test(app = create_app)]
async fn an_invalid_option_is_refused_with_the_errors_of_the_dialog_form(app: Application) -> laravel::Result<()> {
    let admin = user("Admin").await?;
    app.post("/admin/posts/create-option/author_id")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({ "name": "Ann", "email": "not-an-email" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["email"]);
    app.post("/admin/posts/create-option/author_id")
        .acting_as(&admin)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_unprocessable()
        .assert_invalid(&["name", "email"]);
    app.assert_database_count("authors", 0).await;
    Ok(())
}

#[laravel::test(app = create_app)]
async fn the_related_resources_policy_decides_who_may_create(app: Application) -> laravel::Result<()> {
    let reader = user("Reader").await?;
    let editor = user("Editor").await?;
    let body = json!({ "name": "Ann", "email": "ann@example.com" });

    app.post("/admin/posts/create-option/author_id")
        .acting_as(&reader)
        .header("Accept", "application/json")
        .json(&body)
        .await
        .assert_forbidden();
    app.post("/admin/posts/create-option/author_id/form-state")
        .acting_as(&reader)
        .header("Accept", "application/json")
        .json(json!({ "state": body, "validate": ["email"] }))
        .await
        .assert_forbidden();
    app.post("/admin/posts/create-option/author_id")
        .header("Accept", "application/json")
        .json(&body)
        .await
        .assert_forbidden();
    app.assert_database_count("authors", 0).await;

    app.post("/admin/posts/create-option/author_id")
        .acting_as(&editor)
        .header("Accept", "application/json")
        .json(&body)
        .await
        .assert_ok();
    app.assert_database_count("authors", 1).await;
    Ok(())
}

#[laravel::test(app = create_app)]
async fn only_fields_with_a_dialog_accept_options(app: Application) -> laravel::Result<()> {
    let admin = user("Admin").await?;
    for url in [
        "/admin/posts/create-option/editor_id",
        "/admin/posts/create-option/title",
        "/admin/posts/create-option/missing",
    ] {
        app.post(url)
            .acting_as(&admin)
            .header("Accept", "application/json")
            .json(json!({ "name": "Ann", "email": "ann@example.com" }))
            .await
            .assert_not_found();
    }
    app.assert_database_count("authors", 0).await;
    Ok(())
}

#[laravel::test(app = create_app)]
async fn the_dialog_form_reacts_and_validates_like_any_form(app: Application) -> laravel::Result<()> {
    let admin = user("Admin").await?;
    let live = |state: Value, validate: Value| {
        app.post("/admin/posts/create-option/reviewer_id/form-state")
            .acting_as(&admin)
            .header("Accept", "application/json")
            .header("x-allow", "1")
            .json(json!({ "state": state, "validate": validate }))
    };

    let answer = live(json!({ "name": "Vip" }), json!(["reason"])).await.json();
    assert!(answer["errors"]["reason"].as_str().is_some());
    let answer = live(json!({ "name": "Ann" }), json!(["reason"])).await.json();
    assert_eq!(answer["errors"], json!({}));
    Ok(())
}

#[laravel::test(app = create_app)]
async fn custom_persistence_and_authorization_replace_the_resources(app: Application) -> laravel::Result<()> {
    let admin = user("Admin").await?;
    let create_reviewer = |body: Value, allow: bool| {
        let request = app
            .post("/admin/posts/create-option/reviewer_id")
            .acting_as(&admin)
            .header("Accept", "application/json");
        let request = if allow { request.header("x-allow", "1") } else { request };
        request.json(body)
    };

    create_reviewer(json!({ "name": "Rae" }), false)
        .await
        .assert_forbidden();
    app.assert_database_count("authors", 0).await;

    create_reviewer(json!({ "name": "Vip" }), true)
        .await
        .assert_unprocessable()
        .assert_invalid(&["reason"]);
    app.assert_database_count("authors", 0).await;

    let answer = create_reviewer(json!({ "name": "Rae" }), true).await;
    answer.assert_ok();
    assert_eq!(answer.json()["option"]["label"], "Rae");
    app.assert_database_has("authors", json!({ "name": "Rae", "email": "rae@reviewers.test" }))
        .await;
    Ok(())
}

async fn team(name: &str, slug: &str, member: &User) -> laravel::Result<Team> {
    let team = create!(Team { name, slug }).await?;
    team.users().attach(member).await?;
    Ok(team)
}

fn labels(response: &laravel::testing::TestResponse) -> Vec<String> {
    response.json()["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["label"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test(app = app::testing::create_tenant)]
async fn a_created_option_belongs_to_the_current_tenant(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    let bob = User::factory().create().await?;
    let acme = team("Acme", "acme", &alice).await?;
    let globex = team("Globex", "globex", &bob).await?;
    let body = json!({ "name": "Acme Ann", "email": "ann@acme.test" });

    let created = app
        .post("/admin/acme/posts/create-option/author_id")
        .acting_as(&alice)
        .header("Accept", "application/json")
        .json(&body)
        .await;
    created.assert_ok();
    let author = Author::query().first().await?.unwrap();
    assert_eq!(author.team_id, Some(acme.id));
    assert_eq!(
        created.json()["option"],
        json!({ "value": author.id, "label": "Acme Ann" })
    );

    let acme_options = app
        .get("/admin/acme/posts/options/author_id")
        .acting_as(&alice)
        .header("Accept", "application/json")
        .await;
    assert_eq!(labels(&acme_options), ["Acme Ann"]);
    let globex_options = app
        .get("/admin/globex/posts/options/author_id")
        .acting_as(&bob)
        .header("Accept", "application/json")
        .await;
    assert!(labels(&globex_options).is_empty());

    app.post("/admin/globex/posts/create-option/author_id")
        .acting_as(&alice)
        .header("Accept", "application/json")
        .json(json!({ "name": "Sneaky", "email": "sneaky@globex.test" }))
        .await
        .assert_not_found();
    app.post("/admin/acme/posts/create-option/author_id")
        .acting_as(&bob)
        .header("Accept", "application/json")
        .json(json!({ "name": "Sneaky", "email": "sneaky@acme.test" }))
        .await
        .assert_not_found();
    app.assert_database_count("authors", 1).await;
    let _ = globex;
    Ok(())
}
