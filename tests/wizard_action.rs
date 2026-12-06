use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, User};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{
    Action, AdminServiceProvider, Form, Resource, Select, Step, Table, TextColumn, Textarea, Toggle, Wizard, field,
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
        form.field(laravel_admin::TextInput::make("title").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title")).actions([plan()])
    }
}

fn plan() -> Action {
    Action::make("plan")
        .form(
            Form::make().field(Wizard::make([
                Step::make("Status")
                    .description("Draft or live?")
                    .schema([Select::make("status")
                        .required()
                        .options([("draft", "Draft"), ("published", "Published")])]),
                Step::make("Spotlight")
                    .visible_when(field("status").eq("published"))
                    .field(Toggle::make("featured"))
                    .field(
                        Textarea::make("feature_reason")
                            .visible_when(field("featured").is_true())
                            .required_when(field("featured").is_true()),
                    ),
                Step::make("Notes").schema([Textarea::make("notes")]),
            ])),
        )
        .handle(|mut post: Post, data| async move {
            let status = data["status"].as_str().unwrap_or_default().to_owned();
            let featured = data.get("featured").and_then(Value::as_bool).unwrap_or(false);
            let feature_reason = data.get("feature_reason").and_then(Value::as_str).map(str::to_owned);
            let notes = data.get("notes").and_then(Value::as_str).map(str::to_owned);
            update!(post {
                status,
                featured,
                feature_reason,
                notes
            })
            .await?;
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
            providers.add(AdminServiceProvider::new(|panel| panel.guest().resource::<Posts>()));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

async fn plan_form(app: &Application) -> Value {
    let response = app.get("/admin/posts").await;
    let table = response.assert_inertia().prop("table").cloned().unwrap();
    table["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["name"] == "plan")
        .unwrap()["form"]
        .clone()
}

async fn check(app: &Application, state: Value, validate: Value) -> Value {
    app.post("/admin/posts/actions/plan/form-state")
        .header("Accept", "application/json")
        .json(json!({ "state": state, "validate": validate }))
        .await
        .json()
}

#[laravel::test(app = create_app)]
async fn the_dialog_is_a_wizard_over_a_flat_list_of_fields(app: Application) -> laravel::Result<()> {
    Post::factory().create().await?;
    let form = plan_form(&app).await;

    let names: Vec<_> = form["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["status", "featured", "feature_reason", "notes"]);
    assert_eq!(form["stateUrl"], "/admin/posts/actions/plan/form-state");

    let wizard = &form["layout"][0];
    assert_eq!(wizard["type"], "wizard");
    let keys: Vec<_> = wizard["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["status", "spotlight", "notes"]);
    assert_eq!(wizard["steps"][1]["visibleWhen"]["field"], "status");
    assert_eq!(form["fields"][2]["visibleWhen"]["op"], "and");
    Ok(())
}

#[laravel::test(app = create_app)]
async fn each_step_is_validated_by_the_server_before_the_next(app: Application) {
    let answer = check(&app, json!({ "status": "archived" }), json!(["status"])).await;
    assert!(answer["errors"]["status"].as_str().is_some());

    let answer = check(&app, json!({ "status": "draft" }), json!(["status"])).await;
    assert_eq!(answer["errors"], json!({}));
}

#[laravel::test(app = create_app)]
async fn a_step_that_does_not_apply_is_not_validated(app: Application) {
    let state = json!({ "status": "draft", "featured": true });
    let answer = check(&app, state, json!(["featured", "feature_reason"])).await;
    assert_eq!(answer["errors"], json!({}));

    let state = json!({ "status": "published", "featured": true });
    let answer = check(&app, state, json!(["featured", "feature_reason"])).await;
    assert!(answer["errors"]["feature_reason"].as_str().is_some());

    let state = json!({ "status": "published", "featured": false });
    let answer = check(&app, state, json!(["featured", "feature_reason"])).await;
    assert_eq!(answer["errors"], json!({}));
}

#[laravel::test(app = create_app)]
async fn submitting_validates_every_step_and_saves_what_applies(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;
    let url = "/admin/posts/actions/plan";

    app.post(url)
        .json(json!({ "keys": [post.id], "data": { "status": "published", "featured": true } }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["feature_reason"]);
    app.post(url)
        .json(json!({ "keys": [post.id], "data": { "featured": true } }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["status"]);

    app.post(url)
        .json(json!({
            "keys": [post.id],
            "data": { "status": "published", "featured": true, "feature_reason": "Great", "notes": "Check twice" },
        }))
        .await
        .assert_redirect();
    app.assert_database_has(
        "posts",
        json!({ "id": post.id, "status": "published", "featured": true, "feature_reason": "Great", "notes": "Check twice" }),
    )
    .await;
    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn the_registration_page_is_a_wizard(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let page = app.get("/admin/new").acting_as(&user).await;
    page.assert_inertia()
        .equals("form.fields.0.name", "name")
        .equals("form.fields.1.name", "slug")
        .equals("form.layout.0.type", "wizard")
        .equals("form.layout.0.steps.0.key", "team")
        .equals("form.layout.0.steps.1.children.0.name", "slug");

    app.post("/admin/new")
        .acting_as(&user)
        .json(json!({ "name": "Hooli" }))
        .await
        .assert_invalid(&["slug"]);
    Ok(())
}
