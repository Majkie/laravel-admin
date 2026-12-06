//! Navigation visibility, ordering, custom links and the user, nested authorization, and route conflicts.

use app::http::middleware::HandleInertiaRequests;
use app::models::{Author, Post, User};
use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{
    AdminServiceProvider, AdminUser, CollectionPage, Form, NavigationItem, Page, Panel, RecordPage, Relation, Resource,
    Table, TextColumn, TextInput,
};
use serde_json::{Map, Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

#[laravel::input(fills = Post)]
#[validate(anyone)]
struct PostInput {
    title: String,
    status: String,
    author_id: Option<i64>,
}

#[laravel::input(fills = Author)]
#[validate(anyone)]
struct AuthorInput {
    name: String,
    email: String,
}

fn post_form(form: Form) -> Form {
    form.field(TextInput::make("title").required())
}

fn post_table(table: Table) -> Table {
    table.column(TextColumn::make("title"))
}

/// A resource the request may not see.
struct Locked;

impl Resource for Locked {
    type Model = Post;
    type Input = PostInput;

    fn slug() -> String {
        "locked".into()
    }

    fn form(form: Form) -> Form {
        post_form(form)
    }

    fn table(table: Table) -> Table {
        post_table(table)
    }

    async fn can_view_any(_request: &Request) -> laravel::Result<bool> {
        Ok(false)
    }
}

/// A resource that stays out of the navigation but not out of reach.
struct Quiet;

impl Resource for Quiet {
    type Model = Post;
    type Input = PostInput;

    fn slug() -> String {
        "quiet".into()
    }

    fn form(form: Form) -> Form {
        post_form(form)
    }

    fn table(table: Table) -> Table {
        post_table(table)
    }

    fn navigation_group() -> Option<String> {
        Some("Hidden".into())
    }

    async fn show_in_navigation(_request: &Request) -> laravel::Result<bool> {
        Ok(false)
    }
}

/// Authors whose record pages depend on their name: "Locked" may not be updated, "Hidden" not seen.
struct Writers;

impl Resource for Writers {
    type Model = Author;
    type Input = AuthorInput;

    fn slug() -> String {
        "writers".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required())
            .field(TextInput::make("email").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }

    fn navigation_group() -> Option<String> {
        Some("B".into())
    }

    fn navigation_sort() -> i32 {
        2
    }

    fn navigation_icon() -> Option<String> {
        Some("users".into())
    }

    fn relations() -> Vec<Relation> {
        vec![Relation::has_many::<Articles>("author_id").nested().label("Written")]
    }

    async fn can_view(_request: &Request, author: &Author) -> laravel::Result<bool> {
        Ok(author.name != "Hidden")
    }

    async fn can_update(_request: &Request, author: &Author) -> laravel::Result<bool> {
        Ok(author.name != "Locked")
    }
}

/// Posts that exist only under their author.
struct Articles;

impl Resource for Articles {
    type Model = Post;
    type Input = PostInput;

    fn slug() -> String {
        "articles".into()
    }

    fn form(form: Form) -> Form {
        post_form(form)
    }

    fn table(table: Table) -> Table {
        post_table(table)
    }
}

struct Secret;

impl Page for Secret {
    fn slug() -> String {
        "secret".into()
    }

    fn title() -> String {
        "Secret".into()
    }

    fn component() -> String {
        "admin/Secret".into()
    }

    async fn can_view(_request: &Request) -> laravel::Result<bool> {
        Ok(false)
    }
}

struct Unlisted;

impl Page for Unlisted {
    fn slug() -> String {
        "unlisted/deep/page".into()
    }

    fn title() -> String {
        "Unlisted".into()
    }

    fn component() -> String {
        "admin/Unlisted".into()
    }

    async fn show_in_navigation(_request: &Request) -> laravel::Result<bool> {
        Ok(false)
    }

    async fn props(_request: &Request) -> laravel::Result<Map<String, Value>> {
        Ok(Map::from_iter([("deep".to_owned(), json!(true))]))
    }
}

/// Nested under a resource the request may not see, so it is listed with its group instead.
struct Orphan;

impl Page for Orphan {
    fn slug() -> String {
        "orphan".into()
    }

    fn title() -> String {
        "Orphan".into()
    }

    fn component() -> String {
        "admin/Orphan".into()
    }

    fn navigation_group() -> Option<String> {
        Some("A".into())
    }

    fn navigation_parent() -> Option<String> {
        Some("locked".into())
    }
}

fn builder() -> ApplicationBuilder {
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
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

fn with_panel(configure: impl Fn(Panel) -> Panel + Send + Sync + 'static) -> Application {
    builder()
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(configure));
        })
        .create()
}

fn panel() -> Application {
    with_panel(|panel| {
        panel
            .guest()
            .navigation_groups(["B", "A"])
            .navigation_item(
                NavigationItem::make("Docs", "https://example.com/docs")
                    .icon("link")
                    .group("A")
                    .sort(-1)
                    .badge("new"),
            )
            .resource::<Locked>()
            .resource::<Quiet>()
            .resource::<Writers>()
            .page::<Secret>()
            .page::<Unlisted>()
            .page::<Orphan>()
    })
}

fn account() -> Application {
    with_panel(|panel| {
        panel.name("Accounts").user(|request| async move {
            let user: Option<User> = request.user().await?;
            Ok(user.map(|user| AdminUser::new(user.name).email(user.email).logout_url("/logout")))
        })
    })
}

#[laravel::test(app = panel)]
async fn hidden_and_denied_items_leave_the_navigation(app: Application) {
    let response = app.get("/admin").await;
    let navigation = response
        .assert_inertia()
        .prop("admin.navigation")
        .cloned()
        .unwrap_or_default();
    let labels: Vec<Vec<&str>> = navigation
        .as_array()
        .unwrap()
        .iter()
        .map(|group| {
            group["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["label"].as_str().unwrap())
                .collect()
        })
        .collect();
    // No `Locked`, `Quiet`, `Secret` or `Unlisted`; groups in the panel's order, ungrouped items first.
    assert_eq!(labels, [vec!["Dashboard"], vec!["Authors"], vec!["Docs", "Orphan"]]);
}

#[laravel::test(app = panel)]
async fn custom_links_carry_their_icon_group_and_badge(app: Application) {
    app.get("/admin")
        .await
        .assert_inertia()
        .equals("admin.navigation.1.label", "B")
        .equals("admin.navigation.2.label", "A")
        .equals(
            "admin.navigation.2.items.0",
            json!({ "label": "Docs", "url": "https://example.com/docs", "active": false, "icon": "link", "badge": "new" }),
        )
        .equals("admin.navigation.1.items.0.icon", "users");
}

#[laravel::test(app = panel)]
async fn denied_resources_and_pages_answer_403_and_hidden_ones_stay_reachable(app: Application) {
    app.get("/admin/locked").await.assert_forbidden();
    app.get("/admin/secret").await.assert_forbidden();

    app.get("/admin/quiet").await.assert_ok();
    app.get("/admin/unlisted/deep/page")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("deep", true)
        .equals("breadcrumbs.1.label", "Unlisted");
}

#[laravel::test(app = account)]
async fn the_user_hook_fills_the_shared_user(app: Application) -> laravel::Result<()> {
    app.get("/admin").await.assert_unauthorized();

    let user = User::factory().create().await?;
    app.get("/admin").acting_as(&user).await.assert_inertia().equals(
        "admin.user",
        json!({ "name": user.name, "email": user.email, "logoutUrl": "/logout", "profileUrl": null }),
    );

    Ok(())
}

async fn writer(name: &str) -> laravel::Result<Author> {
    create!(Author {
        name,
        email: format!("{name}@example.com"),
    })
    .await
}

#[laravel::test(app = panel)]
async fn a_nested_resource_is_only_reachable_through_its_parent(app: Application) -> laravel::Result<()> {
    let ann = writer("Ann").await?;

    app.get("/admin/articles").await.assert_not_found();
    let response = app.get(format!("/admin/writers/{}/articles", ann.id)).await;
    response
        .assert_inertia()
        .equals("subNavigation.1.label", "Written")
        .equals("breadcrumbs.1.label", "Authors");

    Ok(())
}

#[laravel::test(app = panel)]
async fn nested_writes_need_the_parent_to_be_updatable_and_reads_need_it_visible(
    app: Application,
) -> laravel::Result<()> {
    let locked = writer("Locked").await?;
    let hidden = writer("Hidden").await?;
    let locked_base = format!("/admin/writers/{}/articles", locked.id);
    let hidden_base = format!("/admin/writers/{}/articles", hidden.id);

    // A parent that may be seen but not updated lists its children, but takes no new ones.
    app.get(&locked_base).await.assert_ok();
    app.get(format!("{locked_base}/create")).await.assert_forbidden();
    app.post(&locked_base)
        .form([("title", "New"), ("status", "draft")])
        .await
        .assert_forbidden();
    app.post(format!("{locked_base}/actions/delete"))
        .json(json!({ "keys": [1] }))
        .await
        .assert_forbidden();
    app.assert_database_count("posts", 0).await;

    app.get(&hidden_base).await.assert_forbidden();
    app.get(format!("/admin/writers/{}/articles/1", hidden.id))
        .await
        .assert_forbidden();

    Ok(())
}

#[test]
#[should_panic(expected = "cannot be the slug of a collection page")]
fn a_collection_page_cannot_shadow_a_resource_route() {
    struct Shadowing;

    impl Resource for Shadowing {
        type Model = Post;
        type Input = PostInput;

        fn form(form: Form) -> Form {
            form
        }

        fn table(table: Table) -> Table {
            table
        }

        fn collection_pages() -> Vec<CollectionPage<Self>> {
            vec![CollectionPage::make("create", "admin/Create")]
        }
    }

    drop(with_panel(|panel| panel.guest().resource::<Shadowing>()));
}

#[test]
#[should_panic(expected = "two routes")]
fn a_record_page_cannot_take_the_name_of_a_nested_resource() {
    struct Clashing;

    impl Resource for Clashing {
        type Model = Author;
        type Input = AuthorInput;

        fn form(form: Form) -> Form {
            form
        }

        fn table(table: Table) -> Table {
            table
        }

        fn relations() -> Vec<Relation> {
            vec![Relation::has_many::<Articles>("author_id").nested()]
        }

        fn record_pages() -> Vec<RecordPage<Self>> {
            vec![RecordPage::make("articles", "admin/Articles")]
        }
    }

    drop(with_panel(|panel| panel.guest().resource::<Clashing>()));
}
