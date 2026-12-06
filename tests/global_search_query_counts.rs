//! Kept in its own test binary: the query listener sees every query of the process, so no other test may run alongside.

use std::sync::Mutex;

use app::models::{Author, City, Country, Post, Tag};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;

static QUERIES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn queries() -> Vec<String> {
    std::mem::take(&mut *QUERIES.lock().unwrap())
        .into_iter()
        .map(|sql| sql.to_lowercase())
        .collect()
}

fn selects_from(queries: &[String], table: &str) -> usize {
    queries
        .iter()
        .filter(|sql| sql.starts_with(&format!("select `{table}`.* from `{table}`")))
        .count()
}

#[laravel::test]
async fn a_search_runs_one_query_per_resource(app: Application) -> laravel::Result<()> {
    db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));
    let country = create!(Country { name: "Widgetland" }).await?;
    for index in 0..4 {
        create!(Post {
            title: format!("Widget post {index}")
        })
        .await?;
        create!(Author {
            name: format!("Widget author {index}"),
            email: format!("w{index}@example.com")
        })
        .await?;
        create!(Tag {
            name: format!("widget-{index}")
        })
        .await?;
        create!(City {
            name: format!("Widget city {index}"),
            country_id: country.id
        })
        .await?;
    }

    queries();
    let response = app.get("/admin/-/search?q=widget").await;
    response.assert_ok();
    let ran = queries();

    assert_eq!(response.json()["groups"].as_array().unwrap().len(), 5);
    for table in ["posts", "authors", "tags", "cities", "countries", "products"] {
        assert_eq!(selects_from(&ran, table), 1, "{table}: {ran:#?}");
    }
    assert_eq!(
        ran.len(),
        6,
        "one query for each of the six searchable resources: {ran:#?}"
    );

    for index in 4..12 {
        create!(Post {
            title: format!("Widget post {index}")
        })
        .await?;
    }
    queries();
    app.get("/admin/-/search?q=widget").await.assert_ok();
    assert_eq!(queries().len(), 6, "more matches must not add queries");

    Ok(())
}
