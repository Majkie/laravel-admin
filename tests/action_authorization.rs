//! Authorization and prefill of actions, on a panel whose resource decides by the signed-in user's name:
//! "Admin" may do everything, "Editor" may view, create, and update, "Reader" may only view, and guests nothing.

use app::http::middleware::HandleInertiaRequests;
use app::models::{Author, Post, User};
use laravel::auth::policy;
use laravel::http::Request;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use laravel::{inertia, model};
use laravel_admin::{
    Action, AdminServiceProvider, Checkbox, Form, Resource, Select, Table, TextColumn, TextInput, Textarea,
};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

struct Roles;

#[policy]
impl Roles {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn create(user: &User) -> bool {
        user.name != "Reader"
    }

    pub fn update(user: &User, _post: &Post) -> bool {
        user.name != "Reader"
    }

    pub fn delete(user: &User, _post: &Post) -> bool {
        user.name == "Admin"
    }

    pub fn delete_any(user: &User) -> bool {
        user.name == "Admin"
    }
}

struct Posts;

#[laravel::input(fills = Post)]
#[validate(anyone)]
struct PostInput {
    title: String,
    body: Option<String>,
    status: String,
    author_id: Option<i64>,
    featured: Sometimes<bool>,
}

impl Resource for Posts {
    type Model = Post;
    type Input = PostInput;

    async fn can_view_any(request: &Request) -> laravel::Result<bool> {
        request.can(Roles::view_any, ()).await
    }

    async fn can_create(request: &Request) -> laravel::Result<bool> {
        request.can(Roles::create, ()).await
    }

    async fn can_update(request: &Request, post: &Post) -> laravel::Result<bool> {
        request.can(Roles::update, post).await
    }

    async fn can_delete(request: &Request, post: &Post) -> laravel::Result<bool> {
        request.can(Roles::delete, post).await
    }

    async fn can_delete_any(request: &Request) -> laravel::Result<bool> {
        request.can(Roles::delete_any, ()).await
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required().default("Untitled"))
            .field(Textarea::make("body"))
            .field(
                Select::make("status")
                    .required()
                    .options([("draft", "Draft"), ("published", "Published")]),
            )
            .field(Select::make("author_id").relationship::<Author>("name"))
            .field(Checkbox::make("featured"))
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("title"))
            .actions([
                laravel_admin::EditAction::make(),
                archive(),
                retitle(),
                laravel_admin::DeleteAction::make(),
            ])
            .bulk_actions([archive_selected(), laravel_admin::DeleteBulkAction::make()])
            .header_actions([purge()])
    }
}

/// Visible on drafts, but only an admin may archive.
fn archive() -> Action {
    Action::make("archive")
        .visible(|post: &Post| post.status == "draft")
        .authorize(|request, post: &Post| Box::pin(request.can(Roles::delete, post)))
        .handle(|mut post: Post, _| async move {
            update!(post { status: "archived" }).await?;
            Ok(())
        })
}

/// Every selected record must pass: featured posts are an admin's.
fn archive_selected() -> Action {
    Action::make("archive_selected")
        .authorize(|request, post: &Post| {
            Box::pin(async move { Ok(!post.featured || request.can(Roles::delete, post).await?) })
        })
        .handle(|mut post: Post, _| async move {
            update!(post { status: "archived" }).await?;
            Ok(())
        })
}

fn purge() -> Action {
    Action::make("purge")
        .authorize_request(|request| Box::pin(request.can(Roles::delete_any, ())))
        .handle_header(|_| async { Ok(()) })
}

fn retitle() -> Action {
    Action::make("retitle")
        .form(
            Form::make()
                .field(TextInput::make("title").required())
                .field(Textarea::make("body"))
                .field(Select::make("status").options([("draft", "Draft"), ("published", "Published")]))
                .field(Select::make("author_id").relationship::<Author>("name"))
                .field(TextInput::make("note").default("n/a"))
                .field(Checkbox::make("featured")),
        )
        .fill(|post: &Post| json!({ "body": format!("About {}", post.title), "unknown": 1 }))
        .handle(|_: Post, _| async { Ok(()) })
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

async fn post(title: &str, status: &str, featured: bool) -> laravel::Result<Post> {
    create!(Post {
        title,
        status,
        featured
    })
    .await
}

fn names(items: &Value) -> Vec<String> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap().to_owned())
        .collect()
}

fn row_actions(response: &TestResponse, post: &Post) -> Vec<String> {
    let rows = response.assert_inertia().prop("table.rows.data").cloned().unwrap();
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["key"] == json!(post.id.to_string()))
        .unwrap()
        .clone();
    names(&row["actions"])
}

// Resource hooks, on every route

#[laravel::test(app = create_app)]
async fn a_guest_is_refused_everywhere(app: Application) -> laravel::Result<()> {
    let draft = post("Draft", "draft", false).await?;
    let id = draft.id;

    app.get("/admin/posts").await.assert_forbidden();
    app.get("/admin/posts/create").await.assert_forbidden();
    app.post("/admin/posts")
        .json(json!({ "title": "x", "status": "draft" }))
        .await
        .assert_forbidden();
    app.get(format!("/admin/posts/{id}/edit")).await.assert_forbidden();
    app.put(format!("/admin/posts/{id}"))
        .json(json!({ "title": "x", "status": "draft" }))
        .await
        .assert_forbidden();
    app.delete(format!("/admin/posts/{id}")).await.assert_forbidden();
    app.post("/admin/posts/actions/retitle")
        .json(json!({ "keys": [id], "data": { "title": "x" } }))
        .await
        .assert_forbidden();
    app.assert_database_count("posts", 1).await;

    Ok(())
}

#[laravel::test(app = create_app)]
async fn a_reader_may_only_view(app: Application) -> laravel::Result<()> {
    let reader = user("Reader").await?;
    let draft = post("Draft", "draft", false).await?;
    let id = draft.id;

    let page = app.get("/admin/posts").acting_as(&reader).await;
    page.assert_ok()
        .assert_inertia()
        .equals("resource.createUrl", json!(null));
    assert_eq!(row_actions(&page, &draft), ["retitle"]);
    assert_eq!(
        page.assert_inertia().prop("table.rows.data.0.url").cloned(),
        Some(json!(null))
    );

    app.get("/admin/posts/create")
        .acting_as(&reader)
        .await
        .assert_forbidden();
    app.post("/admin/posts")
        .acting_as(&reader)
        .json(json!({ "title": "x", "status": "draft" }))
        .await
        .assert_forbidden();
    app.get(format!("/admin/posts/{id}/edit"))
        .acting_as(&reader)
        .await
        .assert_forbidden();
    app.put(format!("/admin/posts/{id}"))
        .acting_as(&reader)
        .json(json!({ "title": "Renamed", "status": "draft" }))
        .await
        .assert_forbidden();
    app.delete(format!("/admin/posts/{id}"))
        .acting_as(&reader)
        .await
        .assert_forbidden();
    app.post("/admin/posts/actions/delete")
        .acting_as(&reader)
        .json(json!({ "keys": [id] }))
        .await
        .assert_forbidden();

    app.assert_database_count("posts", 1).await;
    app.assert_database_has("posts", json!({ "id": id, "title": "Draft" }))
        .await;

    Ok(())
}

#[laravel::test(app = create_app)]
async fn an_editor_may_write_but_not_delete(app: Application) -> laravel::Result<()> {
    let editor = user("Editor").await?;
    let draft = post("Draft", "draft", false).await?;
    let id = draft.id;

    let page = app.get("/admin/posts").acting_as(&editor).await;
    page.assert_inertia()
        .equals("resource.createUrl", "/admin/posts/create")
        .equals("table.rows.data.0.url", format!("/admin/posts/{id}/edit"));
    // Archive stays in the schema, since it is visible for the draft, but the row does not offer it.
    assert_eq!(row_actions(&page, &draft), ["edit", "retitle"]);
    let table = page.assert_inertia().prop("table").cloned().unwrap();
    assert_eq!(names(&table["bulkActions"]), ["archive_selected"]);
    assert!(table["headerActions"].as_array().unwrap().is_empty());

    app.get("/admin/posts/create").acting_as(&editor).await.assert_ok();
    app.get(format!("/admin/posts/{id}/edit"))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("deleteUrl", json!(null));
    app.put(format!("/admin/posts/{id}"))
        .acting_as(&editor)
        .json(json!({ "title": "Renamed", "status": "draft" }))
        .await
        .assert_redirect_to("/admin/posts");
    app.post("/admin/posts")
        .acting_as(&editor)
        .json(json!({ "title": "Fresh", "status": "draft" }))
        .await
        .assert_redirect_to("/admin/posts");

    app.delete(format!("/admin/posts/{id}"))
        .acting_as(&editor)
        .await
        .assert_forbidden();
    app.post("/admin/posts/actions/delete")
        .acting_as(&editor)
        .json(json!({ "keys": [id] }))
        .await
        .assert_forbidden();
    app.post("/admin/posts/actions/delete_bulk")
        .acting_as(&editor)
        .json(json!({ "keys": [id] }))
        .await
        .assert_forbidden();
    app.assert_database_count("posts", 2).await;

    Ok(())
}

#[laravel::test(app = create_app)]
async fn an_admin_may_do_everything(app: Application) -> laravel::Result<()> {
    let admin = user("Admin").await?;
    let draft = post("Draft", "draft", false).await?;
    let other = post("Other", "draft", false).await?;

    let page = app.get("/admin/posts").acting_as(&admin).await;
    assert_eq!(row_actions(&page, &draft), ["edit", "archive", "retitle", "delete"]);
    let table = page.assert_inertia().prop("table").cloned().unwrap();
    assert_eq!(names(&table["bulkActions"]), ["archive_selected", "delete_bulk"]);
    assert_eq!(names(&table["headerActions"]), ["purge"]);

    app.post("/admin/posts/actions/purge")
        .from("/admin/posts")
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_redirect_back();
    app.delete(format!("/admin/posts/{}", draft.id))
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/posts");
    app.post("/admin/posts/actions/delete_bulk")
        .from("/admin/posts")
        .acting_as(&admin)
        .json(json!({ "keys": [other.id] }))
        .await
        .assert_redirect_back();
    app.assert_database_count("posts", 0).await;

    Ok(())
}

// Action authorization

#[laravel::test(app = create_app)]
async fn a_visible_but_unauthorized_action_is_refused(app: Application) -> laravel::Result<()> {
    let editor = user("Editor").await?;
    let draft = post("Draft", "draft", false).await?;

    app.post("/admin/posts/actions/archive")
        .acting_as(&editor)
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_forbidden();
    app.post("/admin/posts/actions/archive")
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_forbidden();
    app.assert_database_has("posts", json!({ "id": draft.id, "status": "draft" }))
        .await;

    let admin = user("Admin").await?;
    app.post("/admin/posts/actions/archive")
        .from("/admin/posts")
        .acting_as(&admin)
        .json(json!({ "keys": [draft.id] }))
        .await
        .assert_redirect_back();
    app.assert_database_has("posts", json!({ "id": draft.id, "status": "archived" }))
        .await;

    Ok(())
}

#[laravel::test(app = create_app)]
async fn a_bulk_action_skips_the_records_it_is_not_authorized_for(app: Application) -> laravel::Result<()> {
    let editor = user("Editor").await?;
    let plain = post("Plain", "draft", false).await?;
    let featured = post("Featured", "draft", true).await?;

    // Each row says which bulk actions it allows: featured posts are an admin's to archive.
    let page = app.get("/admin/posts").acting_as(&editor).await;
    let rows = page.assert_inertia().prop("table.rows.data").cloned().unwrap();
    let allowed = |post: &Post| -> Vec<String> {
        let row = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["key"] == json!(post.id.to_string()))
            .unwrap();
        row["bulkActions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(allowed(&plain), ["archive_selected"]);
    assert_eq!(allowed(&featured), Vec::<String>::new());

    app.post("/admin/posts/actions/archive_selected")
        .from("/admin/posts")
        .acting_as(&editor)
        .json(json!({ "keys": [plain.id, featured.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Archive selected completed. 1 of 2 skipped.");
    app.assert_database_has("posts", json!({ "id": plain.id, "status": "archived" }))
        .await;
    app.assert_database_has("posts", json!({ "id": featured.id, "status": "draft" }))
        .await;

    // With nothing the user may archive in the selection, the answer is a refusal.
    app.post("/admin/posts/actions/archive_selected")
        .acting_as(&editor)
        .json(json!({ "keys": [featured.id] }))
        .await
        .assert_forbidden();
    // And an admin may archive the rest.
    let admin = user("Admin").await?;
    app.post("/admin/posts/actions/archive_selected")
        .from("/admin/posts")
        .acting_as(&admin)
        .json(json!({ "matching": {} }))
        .await
        .assert_redirect_back();
    app.assert_database_has("posts", json!({ "id": featured.id, "status": "archived" }))
        .await;

    Ok(())
}

#[laravel::test(app = create_app)]
async fn a_header_action_is_gated_by_the_request(app: Application) -> laravel::Result<()> {
    let editor = user("Editor").await?;

    app.post("/admin/posts/actions/purge")
        .acting_as(&editor)
        .json(json!({}))
        .await
        .assert_forbidden();

    Ok(())
}

// Prefill

#[laravel::test(app = create_app)]
async fn a_row_action_opens_prefilled_from_its_record(app: Application) -> laravel::Result<()> {
    let admin = user("Admin").await?;
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    let with_author = create!(Post {
        title: "Hello",
        body: "Stored body",
        status: "published",
        author_id: ann.id,
        featured: true,
    })
    .await?;
    let bare = post("Bare", "draft", false).await?;

    let page = app.get("/admin/posts").acting_as(&admin).await;
    let table = page.assert_inertia().prop("table").cloned().unwrap();
    let rows = table["rows"]["data"].as_array().unwrap();
    let values = |post: &Post| -> Value {
        let row = rows
            .iter()
            .find(|row| row["key"] == json!(post.id.to_string()))
            .unwrap();
        let action = row["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|action| action["name"] == "retitle")
            .unwrap();
        action["values"].clone()
    };

    // Record attributes fill the form's fields, a fill closure wins over them, and unknown keys are dropped.
    assert_eq!(
        values(&with_author),
        json!({ "title": "Hello", "body": "About Hello", "status": "published", "author_id": ann.id, "featured": true })
    );
    // Null attributes are left out, so the field's default applies; actions without a form carry no values.
    assert_eq!(
        values(&bare),
        json!({ "title": "Bare", "body": "About Bare", "status": "draft", "featured": false })
    );
    let row = rows
        .iter()
        .find(|row| row["key"] == json!(bare.id.to_string()))
        .unwrap();
    assert!(row["actions"][0].get("values").is_none());

    let retitle = table["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["name"] == "retitle")
        .unwrap();
    let note = retitle["form"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|field| field["name"] == "note")
        .unwrap();
    assert_eq!(note["default"], "n/a");
    assert!(retitle["form"]["fields"][0].get("default").is_none());

    Ok(())
}

#[laravel::test(app = create_app)]
async fn field_defaults_reach_create_pages_and_queries_keep_winning(app: Application) -> laravel::Result<()> {
    let admin = user("Admin").await?;

    let page = app
        .get("/admin/posts/create?title=Given")
        .acting_as(&admin)
        .await
        .assert_inertia();
    page.equals("form.fields.0.default", "Untitled")
        .equals("values", json!({ "title": "Given" }));
    page.missing("form.fields.1.default");

    Ok(())
}
