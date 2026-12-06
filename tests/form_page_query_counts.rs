//! Kept in its own test binary: the query listener sees every query of the process, so no other test may run alongside.

use std::sync::Mutex;

use laravel::db;
use laravel::testing::prelude::*;
use serde_json::json;

static QUERIES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn queries() -> Vec<String> {
    std::mem::take(&mut *QUERIES.lock().unwrap())
        .into_iter()
        .map(|sql| sql.to_lowercase())
        .filter(|sql| sql.contains("`settings`"))
        .collect()
}

#[laravel::test]
async fn a_form_page_loads_and_saves_its_values_with_one_statement_each(app: Application) -> laravel::Result<()> {
    db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));

    queries();
    app.get("/admin/settings/general").await.assert_ok();
    let shown = queries();
    assert_eq!(shown.len(), 1, "{shown:#?}");
    assert!(
        shown[0].starts_with("select") && shown[0].contains("from `settings`"),
        "{shown:#?}"
    );

    app.post("/admin/settings/general")
        .header("Accept", "application/json")
        .json(json!({ "site_name": "One", "posts_per_page": 10, "maintenance": false }))
        .await
        .assert_redirect();
    let saved = queries();
    assert_eq!(saved.len(), 1, "{saved:#?}");
    assert!(saved[0].starts_with("insert into `settings`"), "{saved:#?}");

    app.post("/admin/settings/general")
        .header("Accept", "application/json")
        .json(json!({ "site_name": "Two", "posts_per_page": 20, "maintenance": false }))
        .await
        .assert_redirect();
    assert_eq!(queries().len(), 1);

    Ok(())
}
