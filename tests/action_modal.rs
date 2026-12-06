use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, User};
use laravel::http::Request;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{
    Action, AdminServiceProvider, AdminUser, Form, Resource, Select, Table, TextColumn, TextInput, field,
};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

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
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("title"))
            .actions([review(), staff_only(), claim()])
            .header_actions([note()])
    }
}

async fn is_admin(request: &Request) -> laravel::Result<bool> {
    let user: Option<User> = request.user().await?;
    Ok(user.is_some_and(|user| user.name == "Admin"))
}

fn review() -> Action {
    Action::make("review")
        .form(
            Form::make()
                .field(
                    Select::make("decision")
                        .required()
                        .options([("approve", "Approve"), ("reject", "Reject")]),
                )
                .field(
                    TextInput::make("reason")
                        .visible_when(field("decision").eq("reject"))
                        .required_when(field("decision").eq("reject")),
                )
                .field(
                    TextInput::make("override")
                        .disabled_using(|state| async move { Ok(!is_admin(state.request()).await?) }),
                )
                .field(
                    TextInput::make("internal").visible_using(|state| async move { is_admin(state.request()).await }),
                ),
        )
        .handle(|mut post: Post, data| async move {
            let body = Value::Object(data).to_string();
            update!(post { body }).await?;
            Ok(())
        })
}

fn staff_only() -> Action {
    Action::make("staff_only")
        .authorize_request(|request| Box::pin(is_admin(request)))
        .form(Form::make().field(TextInput::make("note")))
        .handle(|mut post: Post, _| async move {
            update!(post { body: "ran" }).await?;
            Ok(())
        })
}

fn claim() -> Action {
    Action::make("claim").handle_with(|mut post: Post, _, cx| async move {
        let user = cx.user().await?.map(|user| user.name).unwrap_or_default();
        let id = cx.request().header("x-probe").map(str::to_owned).unwrap_or_default();
        update!(post {
            body: format!("{user}|{id}")
        })
        .await?;
        Ok(())
    })
}

fn note() -> Action {
    Action::make("note").handle_header_with(|_, cx| async move {
        let user = cx.user().await?.map(|user| user.name).unwrap_or_default();
        Post::query().update().body(user).await?;
        Ok(())
    })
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
            providers.add(AdminServiceProvider::new(|panel| {
                panel
                    .guest()
                    .user(|request| async move {
                        let user: Option<User> = request.user().await?;
                        Ok(user.map(|user| AdminUser::new(user.name)))
                    })
                    .resource::<Posts>()
            }));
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

async fn body_of(post: &Post) -> laravel::Result<Value> {
    let post = Post::find(post.id).await?.unwrap();
    Ok(serde_json::from_str(post.body.as_deref().unwrap_or("null")).unwrap_or(Value::Null))
}

#[laravel::test(app = create_app)]
async fn handlers_with_context_see_the_user_and_request(app: Application) -> laravel::Result<()> {
    let editor = user("Editor").await?;
    let post = create!(Post { title: "A" }).await?;

    app.post("/admin/posts/actions/claim")
        .acting_as(&editor)
        .header("x-probe", "42")
        .json(json!({ "keys": [post.id] }))
        .await
        .assert_redirect();
    let stored = Post::find(post.id).await?.unwrap();
    assert_eq!(stored.body.as_deref(), Some("Editor|42"));

    app.post("/admin/posts/actions/note")
        .acting_as(&editor)
        .json(json!({}))
        .await
        .assert_redirect();
    let stored = Post::find(post.id).await?.unwrap();
    assert_eq!(stored.body.as_deref(), Some("Editor"));

    Ok(())
}

#[laravel::test(app = create_app)]
async fn a_hidden_field_is_ignored_and_a_required_one_is_enforced(app: Application) -> laravel::Result<()> {
    let editor = user("Editor").await?;
    let post = create!(Post { title: "A" }).await?;

    app.post("/admin/posts/actions/review")
        .acting_as(&editor)
        .json(json!({ "keys": [post.id], "data": { "decision": "approve", "reason": "forced" } }))
        .await
        .assert_redirect();
    assert_eq!(body_of(&post).await?, json!({ "decision": "approve" }));

    app.post("/admin/posts/actions/review")
        .acting_as(&editor)
        .json(json!({ "keys": [post.id], "data": { "decision": "reject" } }))
        .await
        .assert_status(422);
    assert_eq!(body_of(&post).await?, json!({ "decision": "approve" }));

    app.post("/admin/posts/actions/review")
        .acting_as(&editor)
        .json(json!({ "keys": [post.id], "data": { "decision": "reject", "reason": "dupe" } }))
        .await
        .assert_redirect();
    assert_eq!(body_of(&post).await?, json!({ "decision": "reject", "reason": "dupe" }));

    Ok(())
}

#[laravel::test(app = create_app)]
async fn server_closures_decide_which_fields_a_user_may_submit(app: Application) -> laravel::Result<()> {
    let editor = user("Editor").await?;
    let admin = user("Admin").await?;
    let post = create!(Post { title: "A" }).await?;
    let data = json!({ "decision": "approve", "override": "x", "internal": "y" });

    app.post("/admin/posts/actions/review")
        .acting_as(&editor)
        .json(json!({ "keys": [post.id], "data": data }))
        .await
        .assert_redirect();
    assert_eq!(body_of(&post).await?, json!({ "decision": "approve" }));

    app.post("/admin/posts/actions/review")
        .acting_as(&admin)
        .json(json!({ "keys": [post.id], "data": data }))
        .await
        .assert_redirect();
    assert_eq!(
        body_of(&post).await?,
        json!({ "decision": "approve", "override": "x", "internal": "y" })
    );

    Ok(())
}

#[laravel::test(app = create_app)]
async fn an_unauthorized_action_cannot_be_forced_with_a_modal_submission(app: Application) -> laravel::Result<()> {
    let editor = user("Editor").await?;
    let post = create!(Post { title: "A" }).await?;

    app.post("/admin/posts/actions/staff_only")
        .acting_as(&editor)
        .json(json!({ "keys": [post.id], "data": { "note": "hi" } }))
        .await
        .assert_forbidden();
    assert_eq!(Post::find(post.id).await?.unwrap().body, None);

    Ok(())
}
