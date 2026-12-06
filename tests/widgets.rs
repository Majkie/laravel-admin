use app::models::{Author, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

async fn seed() -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    create!(Post {
        title: "Alpha",
        status: "published",
        author_id: ann.id
    })
    .await?;
    create!(Post {
        title: "Bravo",
        status: "draft"
    })
    .await?;
    create!(Post {
        title: "Charlie",
        status: "draft"
    })
    .await?;
    Ok(())
}

#[laravel::test]
async fn the_dashboard_renders_before_its_widgets_load(app: Application) -> laravel::Result<()> {
    seed().await?;

    let page = app.get("/admin").await.assert_inertia();

    page.equals("title", "Dashboard")
        .has("resources")
        .missing("widgets")
        .missing("widget_latest_posts")
        .has_count("widgetSlots", 4)
        .equals("widgetSlots.0.prop", "widgets")
        .equals("widgetSlots.1.prop", "widget_status_mix")
        .equals("widgetSlots.3.prop", "widget_latest_posts")
        .equals("widgetSlots.3.columnSpan", 12)
        .deferred("default", &["widgets"])
        .deferred("widget_status_mix", &["widget_status_mix"])
        .deferred("widget_daily_status", &["widget_daily_status"])
        .deferred("widget_latest_posts", &["widget_latest_posts"]);

    Ok(())
}

#[laravel::test]
async fn the_deferred_dashboard_widgets_describe_the_data(app: Application) -> laravel::Result<()> {
    seed().await?;

    let page = app.get("/admin").await.assert_inertia().load_deferred_props().await;

    page.has_count("widgets", 6)
        .equals("widgets.0.type", "stat")
        .equals("widgets.0.name", "posts")
        .equals("widgets.0.props.value", 3)
        .equals("widgets.0.props.trend", "up")
        .has_count("widgets.0.props.series", 14)
        .equals("widgets.1.props.value", 1)
        .equals("widgets.2.props.label", "Drafts")
        .equals("widgets.2.props.value", 2)
        .equals("widgets.3.props.value", 1)
        .equals("widgets.4.type", "chart")
        .equals("widgets.4.props.kind", "bar")
        .equals("widgets.4.props.labels", json!(["Draft", "Published"]))
        .equals(
            "widgets.4.props.datasets.0",
            json!({ "label": "Posts", "data": [2, 1] }),
        )
        .equals("widgets.5.props.kind", "area")
        .has_count("widgets.5.props.labels", 14)
        .equals("widgets.5.props.datasets.0.data.13", 3)
        .equals("widget_latest_posts.type", "table")
        .equals("widget_latest_posts.name", "latest_posts")
        .equals("widget_latest_posts.columnSpan", 12)
        .equals("widget_latest_posts.props.table.params.sort", "latest_posts_sort")
        .has_count("widget_latest_posts.props.table.rows.data", 3);

    Ok(())
}

#[laravel::test]
async fn the_table_widget_has_its_own_query_parameters(app: Application) -> laravel::Result<()> {
    for index in 0..7 {
        create!(Post {
            title: format!("Post {index}")
        })
        .await?;
    }

    let page = app
        .get("/admin?latest_posts_page=2&sort=title")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;

    page.equals("widget_latest_posts.props.table.rows.current_page", 2)
        .has_count("widget_latest_posts.props.table.rows.data", 2)
        .equals("widget_latest_posts.props.table.sort.column", "created_at");

    Ok(())
}

#[laravel::test]
async fn a_resource_declares_header_widgets(app: Application) -> laravel::Result<()> {
    seed().await?;
    create!(Post {
        title: "Delta",
        featured: true
    })
    .await?;

    let page = app.get("/admin/posts").await.assert_inertia();
    page.has("table").missing("widgets").deferred("default", &["widgets"]);

    page.load_deferred_props()
        .await
        .has_count("widgets", 2)
        .equals(
            "widgets.0.props",
            json!({ "label": "Drafts", "value": 3, "color": "yellow" }),
        )
        .equals("widgets.1.props.value", 1);

    Ok(())
}

#[laravel::test]
async fn resources_without_widgets_send_no_widgets_prop(app: Application) {
    app.get("/admin/authors")
        .await
        .assert_inertia()
        .missing("widgets")
        .has_count_in("table.rows.data", 0..=0);
}

#[laravel::test]
async fn widgets_work_on_a_page_outside_the_panel(app: Application) -> laravel::Result<()> {
    seed().await?;

    app.get("/posts")
        .await
        .assert_inertia()
        .missing("admin")
        .has_count("widgets", 1)
        .equals("widgets.0.type", "stat")
        .equals("widgets.0.columnSpan", 4)
        .equals("widgets.0.props.value", 3)
        .equals("widgets.0.props.description", "2 still drafts");

    Ok(())
}
