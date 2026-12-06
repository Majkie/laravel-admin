//! The date range and query builder filters, driven through the playground's posts table.

use app::models::{Post, Tag};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{ToSpan, civil};
use serde_json::{Value, json};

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

async fn query(app: &Application, tree: Value) -> TestResponse {
    app.get(format!("/admin/posts?filters[query]={}", encode(&tree.to_string())))
        .await
}

async fn seed() -> laravel::Result<()> {
    let tag = create!(Tag { name: "rust" }).await?;
    let first = create!(Post {
        title: "Alpha",
        status: "published",
        featured: true,
        sort_order: 5
    })
    .await?;
    first.tags().attach(&tag).await?;
    create!(Post {
        title: "Bravo",
        status: "draft",
        sort_order: 15
    })
    .await?;
    create!(Post {
        title: "Charlie",
        status: "published",
        sort_order: 25
    })
    .await?;
    Ok(())
}

async fn dated() -> laravel::Result<()> {
    let today = laravel::time::today();
    for (title, days) in [("Today", 0), ("Last week", 5), ("Long ago", 60)] {
        create!(Post {
            title,
            published_at: today.checked_sub(days.days()).unwrap_or(today)
        })
        .await?;
    }
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn date_ranges_resolve_presets_and_explicit_days(app: Application) -> laravel::Result<()> {
    dated().await?;
    let today: civil::Date = laravel::time::today();

    let response = app.get("/admin/posts?filters[created_at]=today").await;
    assert_eq!(titles(&response), ["Last week", "Long ago", "Today"]);
    response
        .assert_inertia()
        .equals("table.filters.3.type", "date_range")
        .equals("table.filters.3.value", "today")
        .equals(
            "table.filters.3.config.presets.0",
            json!({ "value": "today", "label": "Today" }),
        );

    let last_week = format!("{}..{}", today.checked_sub(7.days()).unwrap_or(today), today);
    let response = app.get(format!("/admin/posts?filters[published_at]={last_week}")).await;
    assert_eq!(titles(&response).len(), 3, "published_at is not a filter of the table");

    let range = app.get(format!("/admin/posts?filters[created_at]={today}..")).await;
    assert_eq!(titles(&range).len(), 3);
    let closed = app
        .get(format!(
            "/admin/posts?filters[created_at]=..{}",
            today.checked_sub(1.days()).unwrap_or(today)
        ))
        .await;
    assert!(titles(&closed).is_empty());
    let garbage = app.get("/admin/posts?filters[created_at]=2026-13-45..nope").await;
    assert_eq!(titles(&garbage).len(), 3);
    garbage.assert_inertia().equals("table.filters.3.value", Value::Null);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn the_query_builder_combines_typed_constraints_in_nested_groups(app: Application) -> laravel::Result<()> {
    seed().await?;

    let text_and_number = query(
        &app,
        json!({ "op": "and", "items": [
            { "field": "title", "operator": "contains", "value": "a" },
            { "field": "id", "operator": "gt", "value": "1" },
        ]}),
    )
    .await;
    assert_eq!(titles(&text_and_number), ["Bravo", "Charlie"]);

    let nested = query(
        &app,
        json!({ "op": "or", "items": [
            { "field": "title", "operator": "equals", "value": "Alpha" },
            { "op": "and", "items": [
                { "field": "status", "operator": "is", "value": "published" },
                { "field": "title", "operator": "starts_with", "value": "Ch" },
            ]},
        ]}),
    )
    .await;
    assert_eq!(titles(&nested), ["Alpha", "Charlie"]);

    let featured = query(
        &app,
        json!({ "op": "and", "items": [{ "field": "featured", "operator": "is_true" }] }),
    )
    .await;
    assert_eq!(titles(&featured), ["Alpha"]);

    let tagged = query(
        &app,
        json!({ "op": "and", "items": [{ "field": "tags", "operator": "exists" }] }),
    )
    .await;
    assert_eq!(titles(&tagged), ["Alpha"]);
    let untagged = query(
        &app,
        json!({ "op": "and", "items": [{ "field": "tags", "operator": "not_exists" }] }),
    )
    .await;
    assert_eq!(titles(&untagged), ["Bravo", "Charlie"]);

    let none = query(
        &app,
        json!({ "op": "and", "items": [{ "field": "published_at", "operator": "is_empty" }] }),
    )
    .await;
    assert_eq!(titles(&none), ["Alpha", "Bravo", "Charlie"]);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn the_query_builder_drops_what_it_was_not_built_with(app: Application) -> laravel::Result<()> {
    seed().await?;

    for tree in [
        json!({ "op": "and", "items": [{ "field": "body", "operator": "contains", "value": "x" }] }),
        json!({ "op": "and", "items": [{ "field": "title", "operator": "gt", "value": "x" }] }),
        json!({ "op": "and", "items": [{ "field": "id", "operator": "gt", "value": "1; drop table posts" }] }),
        json!({ "op": "and", "items": [{ "field": "status", "operator": "is", "value": "archived" }] }),
        json!({ "op": "and", "items": [{ "field": "title\"; drop table posts; --", "operator": "equals", "value": "x" }] }),
        json!("nonsense"),
    ] {
        let response = query(&app, tree.clone()).await;
        assert_eq!(titles(&response).len(), 3, "{tree}");
        response.assert_inertia().equals("table.filters.4.value", Value::Null);
    }

    let hostile = query(
        &app,
        json!({ "op": "and", "items": [{ "field": "title", "operator": "equals", "value": "x' OR '1'='1" }] }),
    )
    .await;
    assert!(
        titles(&hostile).is_empty(),
        "values are bound, never written into the SQL"
    );
    assert_eq!(Post::query().count().await?, 3);

    let mut deep = json!({ "field": "title", "operator": "equals", "value": "Alpha" });
    for _ in 0..8 {
        deep = json!({ "op": "and", "items": [deep] });
    }
    assert_eq!(
        titles(&query(&app, deep).await).len(),
        3,
        "a tree deeper than four groups is dropped"
    );

    let kept = query(
        &app,
        json!({ "op": "and", "items": [
            { "field": "title", "operator": "equals", "value": "Alpha" },
            { "field": "body", "operator": "contains", "value": "ignored" },
        ]}),
    )
    .await;
    assert_eq!(titles(&kept), ["Alpha"]);
    kept.assert_inertia().equals(
        "table.filters.4.value",
        json!({ "op": "and", "items": [{ "field": "title", "operator": "equals", "value": "Alpha" }] }).to_string(),
    );
    Ok(())
}
