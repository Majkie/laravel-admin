use laravel::inertia;
use laravel::testing::prelude::*;
use laravel_admin::{AdminServiceProvider, Chart, Dataset, Stat, Trend, Widget, Widgets};
use serde_json::json;

#[test]
fn a_stat_serializes_to_the_widget_contract() {
    let stat: Widget = Stat::make("Total posts", 1280)
        .description("12% more than last week")
        .trend(Trend::Up)
        .color("green")
        .series([3, 5, 4, 9])
        .into();

    assert_eq!(
        serde_json::to_value(stat).unwrap(),
        json!({
            "type": "stat",
            "name": "total_posts",
            "columnSpan": 3,
            "props": {
                "label": "Total posts",
                "value": 1280,
                "description": "12% more than last week",
                "trend": "up",
                "color": "green",
                "series": [3, 5, 4, 9],
            },
        })
    );
}

#[test]
fn a_stat_only_sends_the_props_it_was_given() {
    let stat = serde_json::to_value(Widget::from(Stat::make("Revenue", "$4.2k"))).unwrap();

    assert_eq!(stat["props"], json!({ "label": "Revenue", "value": "$4.2k" }));
}

#[test]
fn a_chart_serializes_labels_and_datasets() {
    let chart: Widget = Chart::bar("Posts per status")
        .description("All time")
        .labels(["Draft", "Published"])
        .dataset("Posts", [4, 9])
        .with_dataset(Dataset::make("Featured", [1.5, 2.0]).color("blue"))
        .column_span(12)
        .into();

    assert_eq!(
        serde_json::to_value(chart).unwrap(),
        json!({
            "type": "chart",
            "name": "posts_per_status",
            "columnSpan": 12,
            "props": {
                "kind": "bar",
                "heading": "Posts per status",
                "description": "All time",
                "labels": ["Draft", "Published"],
                "datasets": [
                    { "label": "Posts", "data": [4, 9] },
                    { "label": "Featured", "data": [1.5, 2.0], "color": "blue" },
                ],
            },
        })
    );
}

#[test]
fn a_line_chart_starts_empty() {
    let chart = serde_json::to_value(Widget::from(Chart::line("Visits"))).unwrap();

    assert_eq!(chart["props"]["kind"], "line");
    assert_eq!(chart["props"]["labels"], json!([]));
    assert_eq!(chart["props"]["datasets"], json!([]));
}

#[test]
fn custom_widgets_carry_their_own_props() {
    let widget = Widget::custom("revenue").name("eu").column_span(40).prop("amount", 120);

    assert_eq!(
        serde_json::to_value(widget).unwrap(),
        json!({ "type": "revenue", "name": "eu", "columnSpan": 12, "props": { "amount": 120 } })
    );
}

struct Shared;

impl inertia::Middleware for Shared {}

fn app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("SESSION_DRIVER", "memory"), ("INERTIA_SSR", "false")])
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| {
                panel.path("/").guest().widgets(|request| async move {
                    let bonus = request.uri().query().unwrap_or_default().len();
                    Ok(vec![Stat::make("Visits", 42 + bonus).into()])
                })
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(Shared));
            });
        })
        .create()
}

#[laravel::test(app = app)]
async fn panel_widgets_are_a_deferred_dashboard_prop(app: Application) {
    let page = app.get("/").header("X-Inertia", "true").await.assert_inertia();

    page.equals("title", "Dashboard")
        .missing("widgets")
        .deferred("default", &["widgets"]);

    page.load_deferred_props()
        .await
        .equals("widgets.0.type", "stat")
        .equals("widgets.0.props.value", 42);
}

#[laravel::test(app = app)]
async fn widgets_see_the_request_they_were_deferred_from(app: Application) {
    let page = app.get("/?x=1").header("X-Inertia", "true").await.assert_inertia();

    page.load_deferred_props().await.equals("widgets.0.props.value", 45);
}

#[tokio::test]
async fn widgets_load_eagerly_for_standalone_use() -> laravel::Result<()> {
    let widgets = Widgets::new(|_| async { Ok(vec![Widget::custom("note")]) });
    let request =
        laravel::http::Request::from_http(laravel::axum::http::Request::new(laravel::axum::body::Body::empty()));

    let loaded = widgets.load(&request).await?;

    assert_eq!(serde_json::to_value(&loaded)?[0]["type"], "note");
    Ok(())
}
