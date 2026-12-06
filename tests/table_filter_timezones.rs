use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, User};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::{inertia, model};
use laravel_admin::{
    AdminServiceProvider, DateRangeFilter, Form, Panel, QueryBuilder, Resource, Table, TextColumn, TextInput,
};
use serde_json::Value;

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
            .column(TextColumn::make("created_at").date_time())
            .column(TextColumn::make("updated_at").date_time().timezone("Asia/Tokyo"))
            .filter(DateRangeFilter::make("created_at"))
            .filter(DateRangeFilter::make("updated_at").timezone("Asia/Tokyo"))
            .filter(QueryBuilder::make("query").date("created_at"))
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
                panel.guest().timezone("Europe/Berlin").resource::<Posts>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

async fn seed(rows: &[(&str, &str)]) -> laravel::Result<()> {
    for (title, at) in rows {
        let at: Timestamp = at.parse().unwrap();
        create!(Post {
            title: *title,
            created_at: at,
            updated_at: at
        })
        .await?;
    }
    Ok(())
}

fn titles(response: &TestResponse) -> Vec<String> {
    let mut titles: Vec<String> = response
        .assert_inertia()
        .prop("table.rows.data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|row| row["values"]["title"].as_str().unwrap_or_default().to_owned())
        .collect();
    titles.sort();
    titles
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[laravel::test(app = app)]
async fn a_day_range_is_the_panels_day_not_the_utc_day(app: Application) -> laravel::Result<()> {
    seed(&[
        ("Early", "2026-12-01T23:30:00Z"),
        ("Late", "2026-12-02T22:30:00Z"),
        ("Next", "2026-12-02T23:30:00Z"),
    ])
    .await?;

    let berlin = app.get("/admin/posts?filters[created_at]=2026-12-02..2026-12-02").await;
    assert_eq!(titles(&berlin), ["Early", "Late"]);

    let open_start = app.get("/admin/posts?filters[created_at]=2026-12-03..").await;
    assert_eq!(titles(&open_start), ["Next"]);
    let open_end = app.get("/admin/posts?filters[created_at]=..2026-12-01").await;
    assert!(titles(&open_end).is_empty());
    Ok(())
}

#[laravel::test(app = app)]
async fn a_filter_zone_beats_the_panels(app: Application) -> laravel::Result<()> {
    seed(&[
        ("Tokyo evening", "2026-12-02T14:30:00Z"),
        ("Tokyo next day", "2026-12-02T15:30:00Z"),
    ])
    .await?;
    let tokyo = app.get("/admin/posts?filters[updated_at]=2026-12-02..2026-12-02").await;
    assert_eq!(titles(&tokyo), ["Tokyo evening"]);
    let berlin = app.get("/admin/posts?filters[created_at]=2026-12-02..2026-12-02").await;
    assert_eq!(titles(&berlin), ["Tokyo evening", "Tokyo next day"]);
    Ok(())
}

#[laravel::test(app = app)]
async fn a_day_that_is_23_hours_long_ends_at_the_next_local_midnight(app: Application) -> laravel::Result<()> {
    seed(&[
        ("Before", "2026-03-28T22:30:00Z"),
        ("Start", "2026-03-28T23:30:00Z"),
        ("End", "2026-03-29T21:30:00Z"),
        ("After", "2026-03-29T22:30:00Z"),
    ])
    .await?;
    let spring = app.get("/admin/posts?filters[created_at]=2026-03-29..2026-03-29").await;
    assert_eq!(titles(&spring), ["End", "Start"]);
    Ok(())
}

#[laravel::test(app = app)]
async fn query_builder_dates_use_the_panels_day(app: Application) -> laravel::Result<()> {
    seed(&[
        ("Early", "2026-12-01T23:30:00Z"),
        ("Late", "2026-12-02T22:30:00Z"),
        ("Next", "2026-12-02T23:30:00Z"),
    ])
    .await?;
    let tree = |operator: &str| {
        let tree = serde_json::json!({ "op": "and", "items": [
            { "field": "created_at", "operator": operator, "value": "2026-12-02" },
        ]});
        format!("/admin/posts?filters[query]={}", encode(&tree.to_string()))
    };
    assert_eq!(titles(&app.get(tree("on")).await), ["Early", "Late"]);
    assert_eq!(titles(&app.get(tree("before")).await), Vec::<String>::new());
    assert_eq!(titles(&app.get(tree("after")).await), ["Next"]);
    assert_eq!(titles(&app.get(tree("on_or_before")).await), ["Early", "Late"]);
    assert_eq!(titles(&app.get(tree("on_or_after")).await), ["Early", "Late", "Next"]);
    Ok(())
}

#[laravel::test(app = app)]
async fn presets_resolve_against_the_panels_today(app: Application) -> laravel::Result<()> {
    let response = app.get("/admin/posts?filters[created_at]=today").await;
    response.assert_inertia().equals("table.filters.0.value", "today");
    Ok(())
}

#[laravel::test(app = app)]
async fn text_columns_carry_their_zone(app: Application) -> laravel::Result<()> {
    let response = app.get("/admin/posts").await;
    response
        .assert_inertia()
        .equals("table.columns.2.props.timezone", "Asia/Tokyo");
    Ok(())
}
