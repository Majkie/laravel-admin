//! Kept in its own test binary: the query listener sees every query of the process, so no other test may run alongside.

use std::sync::Mutex;

use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, User};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{
    AdminServiceProvider, BadgeColumn, Form, Panel, Resource, SelectFilter, Summarize, Table, TextColumn, TextInput,
};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

static QUERIES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn queries() -> Vec<String> {
    std::mem::take(&mut *QUERIES.lock().unwrap())
        .into_iter()
        .map(|sql| sql.to_lowercase())
        .collect()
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
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("id").summarize(Summarize::Count))
            .column(TextColumn::make("title").sortable())
            .column(TextColumn::make("sort_order").sortable().summarize(Summarize::Sum))
            .column(BadgeColumn::make("status"))
            .filter(SelectFilter::make("status").options([("draft", "Draft"), ("published", "Published")]))
            .groupable(["status"])
            .per_page(2)
    }
}

fn app() -> Application {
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
            providers.add(AdminServiceProvider::new(|panel: Panel| {
                panel.guest().resource::<Posts>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

async fn seed() -> laravel::Result<()> {
    for (title, status, position) in [
        ("A", "draft", 10),
        ("B", "published", 20),
        ("C", "draft", 30),
        ("D", "published", 40),
        ("E", "draft", 50),
    ] {
        create!(Post {
            title,
            status,
            sort_order: position
        })
        .await?;
    }
    Ok(())
}

fn aggregates(queries: &[String]) -> Vec<&String> {
    queries.iter().filter(|sql| sql.contains("union all")).collect()
}

#[laravel::test(app = app)]
async fn summaries_and_groups_run_in_one_aggregate_statement(app: Application) -> laravel::Result<()> {
    db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));
    seed().await?;

    queries();
    let page = app.get("/admin/posts?sort=title").await.assert_inertia();
    let ran = queries();
    page.equals("table.summaries.total.sort_order", 150)
        .equals("table.summaries.page.sort_order", 30)
        .equals("table.summaries.total.id", 5)
        .equals("table.summaries.page.id", 2);
    assert_eq!(aggregates(&ran).len(), 1, "{ran:#?}");
    let posts: Vec<_> = ran
        .iter()
        .filter(|sql| sql.starts_with("select") && sql.contains("posts"))
        .collect();
    assert_eq!(posts.len(), 3, "the page, its count, and the aggregates: {ran:#?}");

    let second = app.get("/admin/posts?sort=title&page=3").await.assert_inertia();
    second
        .equals("table.summaries.page.sort_order", 50)
        .equals("table.summaries.total.sort_order", 150);

    let filtered = app.get("/admin/posts?filters[status]=draft").await.assert_inertia();
    filtered.equals("table.summaries.total.sort_order", 90);

    queries();
    let page = app.get("/admin/posts?group=status&sort=-title").await.assert_inertia();
    let ran = queries();
    assert_eq!(aggregates(&ran).len(), 1, "{ran:#?}");
    assert!(
        ran.iter().any(|sql| sql.contains("group by")),
        "the groups are counted by the database: {ran:#?}"
    );
    let rows = page
        .prop("table.rows.data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let groups: Vec<_> = rows
        .iter()
        .map(|row| row["group"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(groups, ["draft", "draft"], "draft rows come first, newest title first");
    page.equals("table.grouping.active", "status")
        .equals("table.grouping.groups.0.key", "draft")
        .equals("table.grouping.groups.0.count", 3)
        .equals("table.grouping.groups.0.summary.sort_order", 90)
        .equals(
            "table.grouping.options",
            json!([{ "value": "status", "label": "Status" }]),
        );

    let last = app
        .get("/admin/posts?group=status&sort=-title&page=3")
        .await
        .assert_inertia();
    last.equals("table.grouping.groups.0.key", "published")
        .equals("table.grouping.groups.0.count", 2)
        .equals("table.rows.data.0.group", "published");

    let none = app.get("/admin/posts?group=none").await.assert_inertia();
    assert!(none.prop("table.rows.data.0.group").is_none());
    Ok(())
}
