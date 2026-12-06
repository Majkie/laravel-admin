use std::sync::{Arc, Mutex};

use app::models::{Author, Post};
use laravel::model::create;
use laravel::testing::prelude::*;

#[derive(Clone, Default)]
struct Queries(Arc<Mutex<Vec<String>>>);

impl Queries {
    fn listen() -> Self {
        let queries = Self::default();
        let sink = queries.clone();
        laravel::db::listen(move |query| sink.push(query.sql.to_lowercase()));
        queries
    }

    fn push(&self, sql: String) {
        if let Ok(mut all) = self.0.lock() {
            all.push(sql);
        }
    }

    fn take(&self) -> Vec<String> {
        self.0
            .lock()
            .map(|mut all| std::mem::take(&mut *all))
            .unwrap_or_default()
    }

    fn reads(&self, table: &str) -> usize {
        let from = format!("from `{table}`");
        self.take()
            .iter()
            .filter(|sql| sql.starts_with("select") && sql.contains(&from))
            .count()
    }
}

#[laravel::test]
async fn each_dashboard_widget_costs_only_the_queries_it_needs(app: Application) -> laravel::Result<()> {
    for status in ["draft", "published", "draft"] {
        create!(Post { title: "Post", status }).await?;
    }
    create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;

    let queries = Queries::listen();
    let page = app.get("/admin").await.assert_inertia();
    queries.take();

    page.load_deferred_groups(&["default"]).await.has("widgets");
    let batch = queries.take();
    let reads = |table: &str| {
        let from = format!("from `{table}`");
        batch
            .iter()
            .filter(|sql| sql.starts_with("select") && sql.contains(&from))
            .count()
    };
    assert_eq!(reads("posts"), 2, "status counts and the daily series: {batch:#?}");
    assert_eq!(reads("authors"), 1, "{batch:#?}");

    page.load_deferred_groups(&["widget_status_mix"])
        .await
        .has("widget_status_mix");
    assert_eq!(queries.reads("posts"), 1, "one grouped count");

    page.load_deferred_groups(&["widget_daily_status"])
        .await
        .has("widget_daily_status");
    assert_eq!(queries.reads("posts"), 1, "one read of the last days");

    page.load_deferred_groups(&["widget_latest_posts"])
        .await
        .has("widget_latest_posts");
    assert_eq!(queries.reads("posts"), 2, "the page of rows and its total");

    page.reload_only(&["widget_status_mix"]).await.has("widget_status_mix");
    assert_eq!(
        queries.reads("authors"),
        0,
        "a widget that is not requested runs nothing"
    );
    assert_eq!(queries.take().len(), 0);

    Ok(())
}
