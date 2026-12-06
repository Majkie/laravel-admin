use app::models::{Author, Post, Tag};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn author(name: &str) -> laravel::Result<Author> {
    create!(Author {
        name,
        email: format!("{}@example.com", name.to_lowercase().replace(' ', "-")),
    })
    .await
}

async fn tag(name: &str) -> laravel::Result<Tag> {
    create!(Tag { name }).await
}

async fn post(title: &str, author: Option<&Author>, tags: &[&Tag]) -> laravel::Result<Post> {
    let post = create!(Post {
        title,
        author_id: author.map(|author| author.id),
    })
    .await?;
    for tag in tags {
        post.tags().attach(*tag).await?;
    }
    Ok(post)
}

fn titles(response: &TestResponse) -> Vec<String> {
    let rows = response
        .assert_inertia()
        .prop("table.rows.data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    rows.iter()
        .map(|row| row["values"]["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn labels(options: &Value) -> Vec<String> {
    options["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["label"].as_str().unwrap().to_owned())
        .collect()
}

// The options endpoint

#[laravel::test]
async fn the_options_endpoint_searches_by_label_in_order_and_limits_the_page(app: Application) -> laravel::Result<()> {
    for index in (1..=30).rev() {
        tag(&format!("Tag {index:02}")).await?;
    }
    let zed = tag("Zed").await?;

    let response = app.get("/admin/posts/options/tags").await;
    response.assert_ok();
    let page = response.json();
    let all = labels(&page);
    assert_eq!(all.len(), 25);
    assert_eq!(all[0], "Tag 01");
    assert_eq!(all[24], "Tag 25");
    assert_eq!(page["hasMore"], true);

    let response = app.get("/admin/posts/options/tags?search=zE").await;
    assert_eq!(
        response.json(),
        json!({ "options": [{ "value": zed.id, "label": "Zed" }], "hasMore": false })
    );

    let page = app.get("/admin/posts/options/tags?search=Tag%203").await.json();
    assert_eq!(labels(&page), ["Tag 30"]);

    let page = app.get("/admin/posts/options/tags?search=%25").await.json();
    assert_eq!(
        labels(&page),
        Vec::<String>::new(),
        "a literal percent sign matches nothing"
    );

    Ok(())
}

#[laravel::test]
async fn only_relationship_fields_have_options(app: Application) {
    app.get("/admin/posts/options/title").await.assert_status(404);
    app.get("/admin/posts/options/nope").await.assert_status(404);
    app.get("/admin/nope/options/tags").await.assert_status(404);
    app.get("/admin/posts/filter-options/status").await.assert_status(404);
}

#[laravel::test]
async fn a_single_relationship_select_searches_its_own_model(app: Application) -> laravel::Result<()> {
    author("Ann").await?;
    let bob = author("Bob").await?;

    let page = app.get("/admin/posts/options/author_id?search=bo").await.json();
    assert_eq!(page["options"], json!([{ "value": bob.id, "label": "Bob" }]));

    Ok(())
}

// Selected labels

#[laravel::test]
async fn the_edit_page_carries_only_the_selected_labels(app: Application) -> laravel::Result<()> {
    for index in 0..30 {
        author(&format!("Author {index:02}")).await?;
    }
    let ann = author("Ann").await?;
    let (rust, web) = (tag("Rust").await?, tag("Web").await?);
    for index in 0..30 {
        tag(&format!("Other {index:02}")).await?;
    }
    let post = post("Tagged", Some(&ann), &[&web, &rust]).await?;

    let response = app.get(format!("/admin/posts/{}/edit", post.id)).await;
    let inertia = response.assert_inertia();
    inertia
        .equals("values.author_id", ann.id)
        .equals("values.tags", json!([rust.id, web.id]))
        .equals(
            "form.fields.8.props.options",
            json!([{ "value": ann.id, "label": "Ann" }]),
        )
        .equals("form.fields.8.props.optionsUrl", "/admin/posts/options/author_id")
        .equals("form.fields.9.type", "multiselect")
        .equals("form.fields.9.props.searchable", true)
        .equals("form.fields.9.props.optionsUrl", "/admin/posts/options/tags")
        .equals(
            "form.fields.9.props.options",
            json!([{ "value": rust.id, "label": "Rust" }, { "value": web.id, "label": "Web" }]),
        );

    Ok(())
}

#[laravel::test]
async fn the_create_page_labels_a_prefilled_relationship(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    author("Bob").await?;

    let response = app.get(format!("/admin/posts/create?author_id={}", ann.id)).await;
    response.assert_inertia().equals("values.author_id", ann.id).equals(
        "form.fields.8.props.options",
        json!([{ "value": ann.id, "label": "Ann" }]),
    );

    let response = app.get("/admin/posts/create?author_id=999").await;
    response
        .assert_inertia()
        .missing("values.author_id")
        .equals("form.fields.8.props.options", json!([]));

    Ok(())
}

// Syncing the join table

#[laravel::test]
async fn storing_a_post_links_its_tags(app: Application) -> laravel::Result<()> {
    let (rust, web) = (tag("Rust").await?, tag("Web").await?);

    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Linked", "status": "draft", "tags": [rust.id, web.id, rust.id] }))
        .await
        .assert_redirect_to("/admin/posts");

    let saved = Post::query().first().await?.expect("the post was created");
    app.assert_database_count("post_tag", 2).await;
    app.assert_database_has("post_tag", json!({ "post_id": saved.id, "tag_id": rust.id }))
        .await;
    app.assert_database_has("post_tag", json!({ "post_id": saved.id, "tag_id": web.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn updating_a_post_replaces_its_tags(app: Application) -> laravel::Result<()> {
    let (rust, web, php) = (tag("Rust").await?, tag("Web").await?, tag("PHP").await?);
    let post = post("Tagged", None, &[&rust, &web]).await?;
    let url = format!("/admin/posts/{}", post.id);
    let body = |tags: Value| json!({ "title": "Tagged", "status": "draft", "tags": tags });

    app.put(&url)
        .header("Accept", "application/json")
        .json(body(json!([web.id, php.id])))
        .await
        .assert_redirect_to("/admin/posts");
    app.assert_database_count("post_tag", 2).await;
    app.assert_database_missing("post_tag", json!({ "post_id": post.id, "tag_id": rust.id }))
        .await;
    app.assert_database_has("post_tag", json!({ "post_id": post.id, "tag_id": php.id }))
        .await;

    // Tag keys that arrive as text, as a form submits them, are the same keys.
    app.put(&url)
        .header("Accept", "application/json")
        .json(body(json!([rust.id.to_string()])))
        .await
        .assert_redirect_to("/admin/posts");
    app.assert_database_count("post_tag", 1).await;
    app.assert_database_has("post_tag", json!({ "post_id": post.id, "tag_id": rust.id }))
        .await;

    // A request that leaves the field out keeps the tags; an empty list removes them all.
    app.put(&url)
        .header("Accept", "application/json")
        .json(json!({ "title": "Renamed", "status": "draft" }))
        .await
        .assert_redirect_to("/admin/posts");
    app.assert_database_count("post_tag", 1).await;
    app.put(&url)
        .header("Accept", "application/json")
        .json(body(json!([])))
        .await
        .assert_redirect_to("/admin/posts");
    app.assert_database_count("post_tag", 0).await;
    app.assert_database_count("tags", 3).await;

    Ok(())
}

#[laravel::test]
async fn unknown_tag_keys_are_rejected_without_writing_anything(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    let post = post("Tagged", None, &[&rust]).await?;

    let rejected = |tags: Value| {
        let app = &app;
        async move {
            app.post("/admin/posts")
                .header("Accept", "application/json")
                .json(json!({ "title": "Nope", "status": "draft", "tags": tags }))
                .await
        }
    };
    let response = rejected(json!([rust.id, 999])).await;
    response
        .assert_status(422)
        .assert_invalid_messages(&[("tags", "The selected Tags is invalid.")]);
    rejected(json!("rust"))
        .await
        .assert_status(422)
        .assert_invalid(&["tags"]);
    rejected(json!(["rust"]))
        .await
        .assert_status(422)
        .assert_invalid(&["tags"]);
    app.assert_database_count("posts", 1).await;

    app.put(format!("/admin/posts/{}", post.id))
        .header("Accept", "application/json")
        .json(json!({ "title": "Tagged", "status": "draft", "tags": [999] }))
        .await
        .assert_status(422)
        .assert_invalid(&["tags"]);
    app.assert_database_count("post_tag", 1).await;
    app.assert_database_has("post_tag", json!({ "post_id": post.id, "tag_id": rust.id }))
        .await;

    // Every failing field is reported together.
    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "", "status": "draft", "author_id": 999, "tags": [999] }))
        .await
        .assert_status(422)
        .assert_invalid(&["title", "author_id", "tags"]);

    Ok(())
}

#[laravel::test]
async fn deleting_a_post_removes_its_links_but_not_its_tags(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    let post = post("Tagged", None, &[&rust]).await?;

    app.delete(format!("/admin/posts/{}", post.id)).await.assert_redirect();

    app.assert_database_count("post_tag", 0).await;
    app.assert_database_count("tags", 1).await;

    Ok(())
}

// Columns

#[laravel::test]
async fn the_tags_column_lists_each_rows_tags_sorted(app: Application) -> laravel::Result<()> {
    let (rust, web) = (tag("Rust").await?, tag("Web").await?);
    post("Both", None, &[&web, &rust]).await?;
    post("None", None, &[]).await?;

    let response = app.get("/admin/posts?sort=title").await;
    let inertia = response.assert_inertia();
    inertia
        .equals("table.rows.data.0.values.tags", json!(["Rust", "Web"]))
        .equals("table.rows.data.1.values.tags", json!([]))
        .equals(
            "table.columns.6",
            json!({ "type": "badges", "name": "tags", "label": "Tags", "sortable": false, "props": { "max": 3 } }),
        );

    Ok(())
}

#[laravel::test]
async fn a_related_count_column_counts_join_rows_and_sorts(app: Application) -> laravel::Result<()> {
    let (rust, web) = (tag("Rust").await?, tag("Web").await?);
    let lonely = tag("Lonely").await?;
    post("One", None, &[&rust, &web]).await?;
    post("Two", None, &[&rust]).await?;
    post("Three", None, &[&rust]).await?;

    let response = app.get("/admin/tags?sort=-posts_count").await;
    let rows = response.assert_inertia().prop("table.rows.data").cloned().unwrap();
    let counts: Vec<_> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["values"]["name"].as_str().unwrap().to_owned(),
                row["values"]["posts_count"].clone(),
            )
        })
        .collect();
    assert_eq!(
        counts,
        [
            ("Rust".to_owned(), json!(3)),
            ("Web".to_owned(), json!(1)),
            ("Lonely".to_owned(), json!(0))
        ]
    );
    assert_eq!(lonely.name, "Lonely");

    Ok(())
}

// Filters

#[laravel::test]
async fn a_tag_filter_keeps_the_posts_linked_to_the_tag(app: Application) -> laravel::Result<()> {
    let (rust, web) = (tag("Rust").await?, tag("Web").await?);
    post("Both", None, &[&rust, &web]).await?;
    post("Rust only", None, &[&rust]).await?;
    post("Untagged", None, &[]).await?;

    let response = app
        .get(format!("/admin/posts?filters[tags]={}&sort=title", web.id))
        .await;
    assert_eq!(titles(&response), ["Both"]);
    response
        .assert_inertia()
        .equals("table.filters.2.name", "tags")
        .equals("table.filters.2.label", "Tag")
        .equals("table.filters.2.value", web.id.to_string())
        .equals("table.filters.2.searchable", true)
        .equals("table.filters.2.optionsUrl", "/admin/posts/filter-options/tags")
        .equals("table.filters.2.options", json!([{ "value": web.id, "label": "Web" }]));

    let response = app
        .get(format!("/admin/posts?filters[tags]={}&sort=title", rust.id))
        .await;
    assert_eq!(titles(&response), ["Both", "Rust only"]);

    // Without a value, or with one that is no tag, the filter does not apply.
    let response = app.get("/admin/posts?filters[tags]=999").await;
    assert_eq!(titles(&response).len(), 3);
    response
        .assert_inertia()
        .equals("table.filters.2.value", Value::Null)
        .equals("table.filters.2.options", json!([]));
    assert_eq!(titles(&app.get("/admin/posts?filters[tags]=abc").await).len(), 3);

    Ok(())
}

#[laravel::test]
async fn the_author_filter_lists_only_the_applied_author(app: Application) -> laravel::Result<()> {
    let (ann, bob) = (author("Ann").await?, author("Bob").await?);
    post("Ann's", Some(&ann), &[]).await?;
    post("Bob's", Some(&bob), &[]).await?;

    let response = app.get(format!("/admin/posts?filters[author_id]={}", bob.id)).await;
    assert_eq!(titles(&response), ["Bob's"]);
    response
        .assert_inertia()
        .equals("table.filters.1.searchable", true)
        .equals("table.filters.1.options", json!([{ "value": bob.id, "label": "Bob" }]));

    let page = app.get("/admin/posts/filter-options/author_id?search=an").await.json();
    assert_eq!(page["options"], json!([{ "value": ann.id, "label": "Ann" }]));
    let page = app.get("/admin/posts/filter-options/tags").await.json();
    assert_eq!(page["options"], json!([]));

    Ok(())
}

// Relation manager

#[laravel::test]
async fn a_tag_page_lists_the_posts_linked_to_it(app: Application) -> laravel::Result<()> {
    let (rust, web) = (tag("Rust").await?, tag("Web").await?);
    post("Rusty", None, &[&rust]).await?;
    post("Both", None, &[&rust, &web]).await?;
    post("Webby", None, &[&web]).await?;

    let response = app.get(format!("/admin/tags/{}/edit", rust.id)).await;
    let relation = response.assert_inertia().prop("relations.0").cloned().unwrap();
    assert_eq!(relation["name"], "posts");
    assert_eq!(relation["label"], "Posts");
    assert_eq!(relation["createUrl"], Value::Null);
    assert_eq!(relation["table"]["rows"]["total"], 2);
    let mut titles: Vec<_> = relation["table"]["rows"]["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["values"]["title"].as_str().unwrap().to_owned())
        .collect();
    titles.sort();
    assert_eq!(titles, ["Both", "Rusty"]);

    Ok(())
}

// A form and table outside a panel

#[laravel::test]
async fn a_standalone_form_and_table_serve_their_own_options(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    author("Bob").await?;

    // The author field is preloaded, so the page lists every row.
    let response = app.get("/posts/create").await;
    response
        .assert_inertia()
        .equals(
            "form.fields.3.props.options.0",
            json!({ "value": ann.id, "label": "Ann" }),
        )
        .missing("form.fields.3.props.optionsUrl");

    let page = app.get("/posts/options/author_id?search=an").await.json();
    assert_eq!(page["options"], json!([{ "value": ann.id, "label": "Ann" }]));
    app.get("/posts/options/title").await.assert_status(404);

    let response = app.get(format!("/posts?filters[author_id]={}", ann.id)).await;
    response
        .assert_inertia()
        .equals("table.filters.1.searchable", true)
        .equals("table.filters.1.optionsUrl", "/posts/filter-options/author_id")
        .equals("table.filters.1.options", json!([{ "value": ann.id, "label": "Ann" }]));
    let page = app.get("/posts/filter-options/author_id?search=an").await.json();
    assert_eq!(page["options"], json!([{ "value": ann.id, "label": "Ann" }]));

    Ok(())
}
