use app::models::{Author, City, Country, Post, Tag};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn entry<'a>(fields: &'a [Value], name: &str) -> &'a Value {
    fields
        .iter()
        .find(|field| field["name"] == name)
        .unwrap_or_else(|| panic!("no entry `{name}`: {fields:#?}"))
}

fn names(fields: &[Value]) -> Vec<&str> {
    fields.iter().map(|field| field["name"].as_str().unwrap()).collect()
}

#[laravel::test]
async fn an_explicit_infolist_shows_entries_with_relation_values(app: Application) -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    let post = create!(Post {
        title: "Hello",
        author_id: ann.id,
        featured: true
    })
    .await?;
    for name in ["rust", "web"] {
        let tag = create!(Tag { name }).await?;
        post.tags().attach(&tag).await?;
    }

    let response = app.get(format!("/admin/posts/{}", post.id)).await;
    let page = response.assert_inertia();
    let infolist = page.prop("infolist").unwrap();
    let fields = infolist["fields"].as_array().unwrap();

    assert_eq!(infolist["columns"], 3);
    assert_eq!(entry(fields, "title")["type"], "text-entry");
    assert_eq!(entry(fields, "title")["props"]["copyable"], true);
    assert_eq!(entry(fields, "author.name")["label"], "Author");
    assert_eq!(entry(fields, "featured")["type"], "boolean-entry");
    assert_eq!(entry(fields, "cover")["type"], "image-entry");
    assert_eq!(entry(fields, "status")["props"]["badge"], true);
    assert_eq!(infolist["layout"][0]["type"], "section");
    assert_eq!(infolist["layout"][0]["heading"], "Content");

    let values = page.prop("values").unwrap();
    assert_eq!(values["title"], "Hello");
    assert_eq!(values["author.name"], "Ann");
    assert_eq!(values["tags.name"], json!(["rust", "web"]));
    assert_eq!(values["featured"], true);
    assert_eq!(values["status"], "draft");

    Ok(())
}

#[laravel::test]
async fn a_missing_relation_shows_as_an_empty_value(app: Application) -> laravel::Result<()> {
    let post = create!(Post { title: "Orphan" }).await?;

    let response = app.get(format!("/admin/posts/{}", post.id)).await;
    let page = response.assert_inertia();

    assert_eq!(page.prop("values").unwrap()["author.name"], Value::Null);
    assert_eq!(page.prop("values").unwrap()["tags.name"], json!([]));

    Ok(())
}

#[laravel::test]
async fn a_resource_without_an_infolist_derives_one_from_its_form(app: Application) -> laravel::Result<()> {
    let country = create!(Country { name: "Norway" }).await?;

    let response = app.get(format!("/admin/countries/{}", country.id)).await;
    let page = response.assert_inertia();
    let fields = page.prop("infolist").unwrap()["fields"].as_array().unwrap().clone();

    assert_eq!(names(&fields), ["name"]);
    assert_eq!(fields[0]["type"], "text-entry");
    assert_eq!(fields[0]["label"], "Name");
    assert_eq!(page.prop("values").unwrap()["name"], "Norway");

    Ok(())
}

#[laravel::test]
async fn relation_tables_show_on_the_view_page(app: Application) -> laravel::Result<()> {
    let country = create!(Country { name: "Norway" }).await?;
    create!(City {
        name: "Oslo",
        country_id: country.id
    })
    .await?;
    create!(City {
        name: "Bergen",
        country_id: country.id
    })
    .await?;
    let other = create!(Country { name: "Sweden" }).await?;
    create!(City {
        name: "Malmo",
        country_id: other.id
    })
    .await?;

    let response = app.get(format!("/admin/countries/{}", country.id)).await;
    let page = response.assert_inertia();
    let rows = page.prop("relations").unwrap()[0]["table"]["rows"]["data"]
        .as_array()
        .unwrap()
        .clone();
    let mut cities: Vec<&str> = rows.iter().map(|row| row["values"]["name"].as_str().unwrap()).collect();
    cities.sort_unstable();

    assert_eq!(cities, ["Bergen", "Oslo"]);

    Ok(())
}

#[laravel::test]
async fn custom_record_actions_show_in_the_header_but_not_the_builtin_ones(app: Application) -> laravel::Result<()> {
    let draft = create!(Post { title: "Draft" }).await?;
    let published = create!(Post {
        title: "Live",
        status: "published"
    })
    .await?;

    let response = app.get(format!("/admin/posts/{}", draft.id)).await;
    let page = response.assert_inertia();
    let actions = page.prop("recordActions").unwrap();
    let shown: Vec<&str> = actions["row"]["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| action["name"].as_str().unwrap())
        .collect();

    assert_eq!(actions["actionsUrl"], "/admin/posts/actions");
    assert_eq!(actions["row"]["key"], draft.id.to_string());
    assert!(shown.contains(&"publish"), "{shown:?}");
    assert!(shown.contains(&"change_status"), "{shown:?}");
    assert!(
        !shown.contains(&"edit") && !shown.contains(&"delete") && !shown.contains(&"view"),
        "{shown:?}"
    );
    assert!(
        actions["actions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|action| action["name"] != "edit" && action["name"] != "delete")
    );

    let response = app.get(format!("/admin/posts/{}", published.id)).await;
    let page = response.assert_inertia();
    let shown: Vec<&str> = page.prop("recordActions").unwrap()["row"]["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| action["name"].as_str().unwrap())
        .collect();
    assert!(
        !shown.contains(&"publish"),
        "a published post cannot be published again: {shown:?}"
    );

    Ok(())
}

#[laravel::test]
async fn a_header_action_runs_on_the_record_from_the_view_page(app: Application) -> laravel::Result<()> {
    let draft = create!(Post { title: "Draft" }).await?;

    app.post("/admin/posts/actions/publish")
        .json(json!({ "keys": [draft.id.to_string()] }))
        .await
        .assert_redirect();

    assert_eq!(Post::find(draft.id).await?.unwrap().status, "published");

    Ok(())
}

#[laravel::test]
async fn a_user_who_may_only_view_sees_relation_tables_without_actions(app: Application) -> laravel::Result<()> {
    let locked = create!(Country { name: "Locked land" }).await?;
    create!(City {
        name: "Stonetown",
        country_id: locked.id
    })
    .await?;

    let response = app.get(format!("/admin/countries/{}", locked.id)).await;
    let page = response.assert_inertia();
    let relation = &page.prop("relations").unwrap()[0];
    let table = &relation["table"];

    assert_eq!(page.prop("editUrl").unwrap(), &Value::Null);
    assert_eq!(table["rows"]["data"][0]["values"]["name"], "Stonetown");
    assert_eq!(table["actions"], json!([]));
    assert_eq!(table["bulkActions"], json!([]));
    assert_eq!(table["headerActions"], json!([]));

    app.post(format!(
        "/admin/countries/{}/relations/cities/actions/delete",
        locked.id
    ))
    .json(json!({ "keys": ["1"] }))
    .await
    .assert_forbidden();

    Ok(())
}
