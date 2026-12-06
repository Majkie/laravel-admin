use app::models::Post;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

async fn seed() -> laravel::Result<()> {
    for status in ["draft", "draft", "published"] {
        create!(Post { title: "Post", status }).await?;
    }
    Ok(())
}

#[laravel::test]
async fn the_filter_bar_lists_each_filter_with_its_value(app: Application) {
    let page = app.get("/admin").await.assert_inertia();

    page.has_count("dashboardFilters", 2)
        .equals("dashboardFilters.0.name", "period")
        .equals("dashboardFilters.0.type", "date_range")
        .equals("dashboardFilters.0.value", "this_year")
        .has_count("dashboardFilters.0.config.presets", 4)
        .equals("dashboardFilters.1.name", "status")
        .equals("dashboardFilters.1.type", "select")
        .equals("dashboardFilters.1.value", json!(null))
        .has_count("dashboardFilters.1.options", 2);
}

#[laravel::test]
async fn a_dashboard_filter_reaches_every_widget(app: Application) -> laravel::Result<()> {
    seed().await?;

    let page = app
        .get("/admin?filters[status]=published")
        .await
        .assert_inertia()
        .equals("dashboardFilters.1.value", "published")
        .load_deferred_props()
        .await;

    page.equals("widgets.0.props.value", 1)
        .equals("widgets.5.props.datasets.0.data.13", 1)
        .equals("widget_daily_status.props.datasets.0.data.6", 2)
        .equals("widget_daily_status.props.datasets.1.data.6", 1)
        .has_count("widget_latest_posts.props.table.rows.data", 3);

    Ok(())
}

#[laravel::test]
async fn an_unknown_filter_value_falls_back_to_the_default(app: Application) {
    app.get("/admin?filters[status]=bogus&filters[period]=nonsense")
        .await
        .assert_inertia()
        .equals("dashboardFilters.0.value", "this_year")
        .equals("dashboardFilters.1.value", json!(null));
}

#[laravel::test]
async fn an_empty_filter_clears_its_default(app: Application) -> laravel::Result<()> {
    seed().await?;

    let page = app
        .get("/admin?filters[period]=")
        .await
        .assert_inertia()
        .equals("dashboardFilters.0.value", json!(null))
        .load_deferred_props()
        .await;

    page.equals("widgets.0.props.value", 3);

    Ok(())
}

#[laravel::test]
async fn a_custom_range_narrows_the_posts_every_widget_counts(app: Application) -> laravel::Result<()> {
    seed().await?;

    let page = app
        .get("/admin?filters[period]=2001-01-01..2001-12-31")
        .await
        .assert_inertia()
        .equals("dashboardFilters.0.value", "2001-01-01..2001-12-31")
        .load_deferred_props()
        .await;

    page.equals("widgets.0.props.value", 0)
        .has_count("widget_latest_posts.props.table.rows.data", 0);

    Ok(())
}

#[laravel::test]
async fn changing_a_filter_reloads_only_the_widgets(app: Application) -> laravel::Result<()> {
    seed().await?;

    let page = app.get("/admin?filters[status]=draft").await.assert_inertia();

    page.reload_only(&["widgets", "widget_latest_posts", "dashboardFilters"])
        .await
        .missing("resources")
        .has("widgets")
        .has("widget_latest_posts")
        .equals("dashboardFilters.1.value", "draft");

    Ok(())
}

#[laravel::test]
async fn a_chart_filter_picks_its_range_and_ignores_unknown_ones(app: Application) -> laravel::Result<()> {
    let default = app.get("/admin").await.assert_inertia().load_deferred_props().await;
    default
        .has_count("widgets.5.props.labels", 14)
        .equals("widgets.5.props.filter.param", "posts_over_time_filter")
        .equals("widgets.5.props.filter.value", "14")
        .has_count("widgets.5.props.filter.options", 4);

    let ninety = app
        .get("/admin?posts_over_time_filter=90")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    ninety
        .has_count("widgets.5.props.labels", 90)
        .equals("widgets.5.props.filter.value", "90");

    let bogus = app
        .get("/admin?posts_over_time_filter=5")
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    bogus.has_count("widgets.5.props.labels", 14);

    Ok(())
}

#[laravel::test]
async fn lazy_widgets_load_in_their_own_groups(app: Application) -> laravel::Result<()> {
    seed().await?;

    let page = app.get("/admin").await.assert_inertia();

    page.load_deferred_groups(&["widget_status_mix"])
        .await
        .has("widget_status_mix")
        .missing("widgets")
        .missing("widget_latest_posts")
        .equals("widget_status_mix.type", "chart")
        .equals("widget_status_mix.props.kind", "doughnut")
        .equals("widget_status_mix.poll", 30)
        .equals("widget_status_mix.columnSpan", 4)
        .equals("widget_status_mix.columnSpanMd", 6)
        .equals("widget_status_mix.props.labels", json!(["draft", "published"]))
        .equals("widget_status_mix.props.datasets.0.data", json!([2, 1]));

    Ok(())
}

#[laravel::test]
async fn paging_one_table_widget_leaves_the_others_alone(app: Application) -> laravel::Result<()> {
    for index in 0..12 {
        create!(Post {
            title: format!("Post {index}")
        })
        .await?;
    }

    let page = app.get("/admin?latest_posts_page=3").await.assert_inertia();

    page.reload_only(&["widget_latest_posts"])
        .await
        .equals("widget_latest_posts.props.table.rows.current_page", 3)
        .has_count("widget_latest_posts.props.table.rows.data", 2)
        .equals("widget_latest_posts.props.table.params.page", "latest_posts_page")
        .missing("widgets")
        .missing("widget_status_mix");

    Ok(())
}
