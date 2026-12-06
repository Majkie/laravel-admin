use app::models::{Author, Post};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn assert_component(response: &TestResponse, expected: &str) {
    assert_eq!(response.assert_inertia().page().component, expected);
}

async fn author(name: &str) -> laravel::Result<Author> {
    create!(Author {
        name,
        email: format!("{}@example.com", name.to_lowercase()),
    })
    .await
}

async fn post(title: &str, status: &str, featured: bool, author: Option<&Author>) -> laravel::Result<Post> {
    create!(Post {
        title,
        status,
        featured,
        author_id: author.map(|author| author.id),
    })
    .await
}

fn titles(response: &TestResponse) -> Vec<String> {
    let inertia = response.assert_inertia();
    let rows = inertia
        .prop("table.rows.data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    rows.iter()
        .map(|row| row["values"]["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

async fn seed_posts() -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    post("Charlie guide", "draft", false, Some(&ann)).await?;
    post("Alpha notes", "published", true, Some(&bob)).await?;
    post("Bravo story", "published", false, Some(&ann)).await?;
    post("Delta draft", "draft", true, None).await?;
    Ok(())
}

// Store validation

#[laravel::test]
async fn field_rules_reject_a_json_store_with_labelled_messages(app: Application) {
    let response = app
        .post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "x".repeat(300), "status": "archived", "author_id": 999 }))
        .await;

    response
        .assert_status(422)
        .assert_invalid(&["title", "status", "author_id"]);
    let errors = response.json()["errors"].to_string();
    assert!(errors.contains("Title"), "{errors}");
    assert!(errors.contains("Author"), "{errors}");
    app.assert_database_count("posts", 0).await;
}

#[laravel::test]
async fn a_required_field_is_labelled_in_its_message(app: Application) {
    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "status": "draft" }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[("title", "The Title field is required.")]);
}

#[laravel::test]
async fn a_browser_form_redirects_back_with_errors(app: Application) {
    app.post("/admin/posts")
        .from("/admin/posts/create")
        .form([("title", ""), ("status", "draft")])
        .await
        .assert_redirect_back_with_errors(&["title"]);
    app.assert_database_count("posts", 0).await;
}

#[laravel::test]
async fn a_select_rejects_a_value_outside_its_options(app: Application) {
    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Hello", "status": "archived" }))
        .await
        .assert_status(422)
        .assert_invalid(&["status"]);
}

#[laravel::test]
async fn numeric_and_blank_values_decode_into_the_typed_input(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;

    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Json", "status": "published", "author_id": ann.id, "featured": true, "feature_reason": "Editor pick", "body": null }))
        .await
        .assert_redirect();
    app.post("/admin/posts")
        .from("/admin/posts/create")
        .form([
            ("title", "Form".to_owned()),
            ("status", "draft".to_owned()),
            ("author_id", ann.id.to_string()),
            ("body", String::new()),
        ])
        .await
        .assert_redirect_to("/admin/posts");
    app.post("/admin/posts")
        .from("/admin/posts/create")
        .form([("title", "No author"), ("status", "draft"), ("author_id", "")])
        .await
        .assert_redirect_to("/admin/posts");

    app.assert_database_has(
        "posts",
        json!({ "title": "Json", "author_id": ann.id, "featured": true }),
    )
    .await;
    app.assert_database_has("posts", json!({ "title": "Form", "author_id": ann.id }))
        .await;
    app.assert_database_has("posts", json!({ "title": "No author", "author_id": null }))
        .await;

    Ok(())
}

#[laravel::test]
async fn an_author_needs_a_valid_email(app: Application) {
    app.post("/admin/authors")
        .header("Accept", "application/json")
        .json(json!({ "name": "Ann", "email": "nope" }))
        .await
        .assert_status(422)
        .assert_invalid(&["email"]);
    app.post("/admin/authors")
        .header("Accept", "application/json")
        .json(json!({ "name": "Ann", "email": "ann@example.com" }))
        .await
        .assert_redirect_to("/admin/authors");
}

// Forms

#[laravel::test]
async fn a_relationship_select_searches_the_server_instead_of_listing_every_row(
    app: Application,
) -> laravel::Result<()> {
    author("Bob").await?;
    author("Ann").await?;

    let response = app.get("/admin/posts/create").await;
    assert_component(&response, "admin/resources/Create");
    response
        .assert_inertia()
        .equals("form.fields.2.type", "textarea")
        .equals("form.fields.2.props.rows", 6)
        .equals(
            "form.fields.4",
            json!({
                "type": "select", "name": "status", "label": "Status", "required": true,
                "placeholder": null, "helperText": null,
                "props": { "options": [
                    { "value": "draft", "label": "Draft" },
                    { "value": "published", "label": "Published" },
                ] },
            }),
        )
        .equals("form.fields.8.label", "Author")
        .equals("form.fields.8.required", false)
        .equals("form.fields.8.props.options", json!([]))
        .equals("form.fields.8.props.searchable", true)
        .equals("form.fields.8.props.optionsUrl", "/admin/posts/options/author_id")
        .equals("form.fields.9.type", "multiselect")
        .equals("form.fields.6.type", "toggle");

    Ok(())
}

/// The navigation badge of the posts, which runs once for each full page load.
const DRAFT_BADGE: &str = "select count(*) as `aggregate` from `posts` where `posts`.`status` = ?";

// Tables

#[laravel::test]
async fn rows_link_to_their_edit_page_and_show_relationship_labels(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let with_author = post("Written", "published", true, Some(&ann)).await?;
    post("Orphan", "draft", false, None).await?;

    let response = app.get("/admin/posts").await;
    response
        .assert_inertia()
        .scope("table.rows.data.1", |row| {
            row.equals("key", with_author.id.to_string())
                .equals("url", format!("/admin/posts/{}", with_author.id))
                .equals("values.author_id", "Ann")
                .equals("values.status", "published")
                .equals("values.featured", true)
                .equals(
                    "actions.0",
                    json!({ "name": "view", "url": format!("/admin/posts/{}", with_author.id) }),
                )
                .equals(
                    "actions.1",
                    json!({ "name": "edit", "url": format!("/admin/posts/{}/edit", with_author.id) }),
                )
                // The policy keeps featured posts: no delete, and a published post cannot be published again.
                .equals("actions.2.name", "change_status")
                .has_count("actions", 4)
                // Nor the bulk delete or the bulk publish.
                .equals("bulkActions", json!(["assign_author"]))
        })
        // A draft that is not featured can be viewed, edited, published, changed, and deleted.
        .has_count("table.rows.data.0.actions", 6)
        .equals("table.rows.data.0.actions.5.name", "delete")
        .equals("table.rows.data.0.values.author_id", Value::Null)
        .equals(
            "table.columns.2",
            json!({ "type": "text", "name": "author_id", "label": "Author", "sortable": true, "props": {} }),
        )
        .equals(
            "table.columns.3.props.colors",
            json!({ "draft": "gray", "published": "green" }),
        )
        .equals("table.columns.7.props.format", "since")
        .equals("table.columns.7.sortable", true);

    Ok(())
}

#[laravel::test]
async fn the_index_sorts_ascending_and_descending(app: Application) -> laravel::Result<()> {
    seed_posts().await?;

    let ascending = app.get("/admin/posts?sort=title").await;
    assert_eq!(
        titles(&ascending),
        ["Alpha notes", "Bravo story", "Charlie guide", "Delta draft"]
    );
    ascending
        .assert_inertia()
        .equals("table.sort", json!({ "column": "title", "direction": "asc" }));

    let descending = app.get("/admin/posts?sort=-title").await;
    assert_eq!(
        titles(&descending),
        ["Delta draft", "Charlie guide", "Bravo story", "Alpha notes"]
    );
    descending
        .assert_inertia()
        .equals("table.sort", json!({ "column": "title", "direction": "desc" }));

    Ok(())
}

#[laravel::test]
async fn the_default_sort_applies_without_a_sort_parameter(app: Application) -> laravel::Result<()> {
    post("First", "draft", false, None).await?;
    app.travel(1.days());
    post("Second", "draft", false, None).await?;

    let response = app.get("/admin/posts").await;
    assert_eq!(titles(&response), ["Second", "First"]);
    response
        .assert_inertia()
        .equals("table.sort", json!({ "column": "created_at", "direction": "desc" }));

    let ascending = app.get("/admin/posts?sort=created_at").await;
    assert_eq!(titles(&ascending), ["First", "Second"]);

    Ok(())
}

#[laravel::test]
async fn tables_without_a_sort_list_the_newest_key_first(app: Application) -> laravel::Result<()> {
    author("Ann").await?;
    author("Bob").await?;

    let response = app.get("/admin/authors").await;
    response
        .assert_inertia()
        .equals("table.sort", Value::Null)
        .equals("table.rows.data.0.values.name", "Bob");

    Ok(())
}

#[laravel::test]
async fn search_matches_searchable_columns(app: Application) -> laravel::Result<()> {
    seed_posts().await?;

    let response = app.get("/admin/posts?search=%20ALPHA&sort=title").await;
    assert_eq!(titles(&response), ["Alpha notes"]);
    response
        .assert_inertia()
        .equals("table.search", "ALPHA")
        .equals("table.rows.total", 1);

    assert_eq!(titles(&app.get("/admin/posts?search=zzz").await).len(), 0);
    assert_eq!(titles(&app.get("/admin/posts?search=").await).len(), 4);
    assert_eq!(titles(&app.get("/admin/posts?search=%25").await).len(), 0);

    Ok(())
}

#[laravel::test]
async fn filters_apply_by_value_and_combine_with_search(app: Application) -> laravel::Result<()> {
    seed_posts().await?;
    let ann = Author::query().order_by(Author::id).first().await?.expect("an author");

    let drafts = app.get("/admin/posts?filters[status]=draft&sort=title").await;
    assert_eq!(titles(&drafts), ["Charlie guide", "Delta draft"]);
    drafts
        .assert_inertia()
        .equals("table.filters.0.value", "draft")
        .equals("table.filters.0.type", "select")
        .equals("table.filters.0.name", "status")
        .equals(
            "table.filters.0.options.0",
            json!({ "value": "draft", "label": "Draft" }),
        )
        .equals("table.filters.1.value", Value::Null)
        .equals("table.filters.1.label", "Author");

    let by_author = app
        .get(format!("/admin/posts?filters[author_id]={}&sort=title", ann.id))
        .await;
    assert_eq!(titles(&by_author), ["Bravo story", "Charlie guide"]);
    by_author
        .assert_inertia()
        .equals("table.filters.1.value", ann.id.to_string());

    let both = app.get("/admin/posts?filters[status]=draft&search=delta").await;
    assert_eq!(titles(&both), ["Delta draft"]);

    let none = app.get("/admin/posts?filters[status]=published&search=delta").await;
    assert_eq!(titles(&none).len(), 0);

    Ok(())
}

#[laravel::test]
async fn invalid_sorts_and_filters_are_ignored(app: Application) -> laravel::Result<()> {
    seed_posts().await?;

    for query in [
        "sort=body",
        "sort=-nothing",
        "sort=evil%22%3B%20drop",
        "filters[status]=archived",
        "filters[nothing]=1",
        "filters[author_id]=999",
        "filters=oops",
    ] {
        let response = app.get(format!("/admin/posts?{query}")).await;
        response.assert_ok().assert_inertia().equals("table.rows.total", 4);
    }

    app.get("/admin/posts?sort=body")
        .await
        .assert_inertia()
        .equals("table.sort", json!({ "column": "created_at", "direction": "desc" }))
        .equals("table.filters.0.value", Value::Null);

    Ok(())
}

#[laravel::test]
async fn pagination_links_keep_the_query_string(app: Application) -> laravel::Result<()> {
    for index in 0..20 {
        post(&format!("Post {index:02}"), "draft", false, None).await?;
    }

    let response = app
        .get("/admin/posts?sort=title&filters[status]=draft&search=post")
        .await;
    response
        .assert_inertia()
        .has_count("table.rows.data", 15)
        .satisfies::<String>("table.rows.next_page_url", |url| {
            url.contains("sort=title")
                && url.contains("search=post")
                && url.contains("status")
                && url.contains("page=2")
        });

    let second = app.get("/admin/posts?sort=title&page=2").await;
    assert_eq!(titles(&second).first().map(String::as_str), Some("Post 15"));

    Ok(())
}

#[laravel::test]
async fn the_dashboard_counts_authors_too(app: Application) -> laravel::Result<()> {
    author("Ann").await?;

    app.get("/admin")
        .await
        .assert_inertia()
        .equals("resources.1.label", "Authors")
        .equals("resources.1.count", 1);

    Ok(())
}

// Relationship columns

fn column(response: &TestResponse, path: &str, name: &str) -> Vec<Value> {
    let rows = response
        .assert_inertia()
        .prop(path)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    rows.iter().map(|row| row["values"][name].clone()).collect()
}

#[laravel::test]
async fn search_matches_the_parent_label_of_a_relationship_column(app: Application) -> laravel::Result<()> {
    seed_posts().await?;

    assert_eq!(
        titles(&app.get("/admin/posts?search=ann&sort=title").await),
        ["Bravo story", "Charlie guide"]
    );
    assert_eq!(titles(&app.get("/admin/posts?search=BOB").await), ["Alpha notes"]);
    // A title match and an author match share one OR group.
    assert_eq!(
        titles(&app.get("/admin/posts?search=delta&sort=title").await),
        ["Delta draft"]
    );
    assert_eq!(titles(&app.get("/admin/posts?search=%25").await).len(), 0);
    // The foreign key itself is not searched.
    assert_eq!(titles(&app.get("/admin/posts?search=1").await).len(), 0);

    let response = app.get("/admin/posts?search=ann&filters[status]=draft").await;
    assert_eq!(titles(&response), ["Charlie guide"]);
    response.assert_inertia().equals("table.rows.total", 1);

    Ok(())
}

#[laravel::test]
async fn sorting_by_a_relationship_column_orders_by_the_parent_label_across_pages(
    app: Application,
) -> laravel::Result<()> {
    // The first author created sorts last by name, so ordering by the foreign key would differ.
    let zed = author("Zed").await?;
    let amy = author("Amy").await?;
    for index in 0..9 {
        post(&format!("Zed post {index}"), "draft", false, Some(&zed)).await?;
    }
    for index in 0..8 {
        post(&format!("Amy post {index}"), "draft", false, Some(&amy)).await?;
    }
    for index in 0..3 {
        post(&format!("Orphan {index}"), "draft", false, None).await?;
    }

    let mut labels = Vec::new();
    for page in 1..=2 {
        let response = app.get(format!("/admin/posts?sort=author_id&page={page}")).await;
        response
            .assert_inertia()
            .equals("table.sort", json!({ "column": "author_id", "direction": "asc" }));
        labels.extend(column(&response, "table.rows.data", "author_id"));
    }
    assert_eq!(labels.len(), 20);
    let ascending: Vec<_> = labels.iter().map(|label| label.as_str().unwrap_or("")).collect();
    assert!(ascending.is_sorted(), "{ascending:?}");
    assert_eq!(ascending.iter().filter(|label| label.is_empty()).count(), 3);
    assert_eq!(ascending.iter().filter(|label| **label == "Amy").count(), 8);

    let mut descending = Vec::new();
    for page in 1..=2 {
        let response = app.get(format!("/admin/posts?sort=-author_id&page={page}")).await;
        descending.extend(column(&response, "table.rows.data", "author_id"));
    }
    let descending: Vec<_> = descending.iter().map(|label| label.as_str().unwrap_or("")).collect();
    assert_eq!(descending.len(), 20);
    assert!(descending.is_sorted_by(|a, b| a >= b), "{descending:?}");

    Ok(())
}

#[laravel::test]
async fn relationship_search_and_sort_run_in_one_query(app: Application) -> laravel::Result<()> {
    seed_posts().await?;
    let queries = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = queries.clone();
    laravel::db::listen(move |query| {
        if let Ok(mut seen) = seen.lock() {
            seen.push(query.sql.to_string());
        }
    });

    app.get("/admin/posts?search=ann&sort=-author_id&filters[status]=draft")
        .await
        .assert_ok();

    let queries = queries.lock().map(|queries| queries.clone()).unwrap_or_default();
    let selects: Vec<_> = queries
        .iter()
        .filter(|sql| sql.to_lowercase().contains("from `posts`") && !sql.contains(DRAFT_BADGE))
        .collect();
    // The page of rows, its total, and the one aggregate statement of the footer summary, with the author
    // search and sort inlined as subqueries.
    assert_eq!(selects.len(), 3, "{queries:#?}");
    assert_eq!(
        selects
            .iter()
            .filter(|sql| sql.to_lowercase().contains("union all"))
            .count(),
        1,
        "{queries:#?}"
    );
    assert!(selects.iter().all(|sql| sql.contains("authors")), "{queries:#?}");

    Ok(())
}

// Count columns

#[laravel::test]
async fn a_count_column_shows_child_counts_with_one_grouped_query(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    author("Cat").await?;
    post("A1", "draft", false, Some(&ann)).await?;
    post("A2", "draft", false, Some(&ann)).await?;
    post("B1", "draft", false, Some(&bob)).await?;
    post("Orphan", "draft", false, None).await?;

    let queries = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = queries.clone();
    laravel::db::listen(move |query| {
        if let Ok(mut seen) = seen.lock() {
            seen.push(query.sql.to_string());
        }
    });

    let response = app.get("/admin/authors?sort=name").await;
    assert_eq!(
        column(&response, "table.rows.data", "posts_count"),
        [json!(2), json!(1), json!(0)]
    );
    response
        .assert_inertia()
        .equals("table.columns.3.name", "posts_count")
        .equals("table.columns.3.sortable", true);

    let queries = queries.lock().map(|queries| queries.clone()).unwrap_or_default();
    let grouped: Vec<_> = queries
        .iter()
        .filter(|sql| sql.to_lowercase().contains("group by"))
        .collect();
    assert_eq!(grouped.len(), 1, "{queries:#?}");
    let selects = queries
        .iter()
        .filter(|sql| sql.to_lowercase().starts_with("select"))
        .count();
    // Rows, total, and the grouped counts, and the draft count of the navigation badge.
    assert_eq!(selects, 4, "{queries:#?}");

    Ok(())
}

#[laravel::test]
async fn a_count_column_sorts_by_the_count_across_pages(app: Application) -> laravel::Result<()> {
    for index in 0..18 {
        let author = author(&format!("Writer{index:02}")).await?;
        for post_index in 0..index % 4 {
            post(&format!("W{index} P{post_index}"), "draft", false, Some(&author)).await?;
        }
    }

    for (sort, descending) in [("-posts_count", true), ("posts_count", false)] {
        let mut counts = Vec::new();
        for page in 1..=2 {
            let response = app.get(format!("/admin/authors?sort={sort}&page={page}")).await;
            counts.extend(column(&response, "table.rows.data", "posts_count"));
        }
        let counts: Vec<_> = counts.iter().filter_map(Value::as_i64).collect();
        assert_eq!(counts.len(), 18);
        if descending {
            assert!(counts.is_sorted_by(|a, b| a >= b), "{counts:?}");
        } else {
            assert!(counts.is_sorted(), "{counts:?}");
        }
    }

    Ok(())
}

// Relation managers

#[laravel::test]
async fn the_edit_page_lists_the_related_table_scoped_to_the_parent(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    let bob = author("Bob").await?;
    let first = post("Ann first", "draft", false, Some(&ann)).await?;
    post("Ann second", "published", false, Some(&ann)).await?;
    post("Bob only", "draft", false, Some(&bob)).await?;
    post("Orphan", "draft", false, None).await?;

    let response = app.get(format!("/admin/authors/{}/edit", ann.id)).await;
    assert_component(&response, "admin/resources/Edit");
    let inertia = response.assert_inertia();
    inertia
        .has_count("relations", 1)
        .equals("relations.0.name", "posts")
        .equals("relations.0.label", "Posts")
        .equals(
            "relations.0.createUrl",
            format!("/admin/authors/{}/posts/create", ann.id),
        )
        .equals("relations.0.table.rows.total", 2)
        .equals("relations.0.table.params.search", "posts_search")
        .equals("relations.0.table.params.sort", "posts_sort")
        .equals("relations.0.table.params.page", "posts_page")
        .equals("relations.0.table.params.filters", "posts_filters")
        .equals(
            "relations.0.table.sort",
            json!({ "column": "created_at", "direction": "desc" }),
        );
    let rows = inertia
        .prop("relations.0.table.rows.data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut titles: Vec<_> = rows
        .iter()
        .map(|row| row["values"]["title"].as_str().unwrap_or(""))
        .collect();
    titles.sort_unstable();
    assert_eq!(titles, ["Ann first", "Ann second"]);
    assert!(
        rows.iter()
            .any(|row| row["url"] == json!(format!("/admin/authors/{}/posts/{}", ann.id, first.id)))
    );

    Ok(())
}

#[laravel::test]
async fn relation_tables_read_only_their_prefixed_parameters(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;
    for index in 0..20 {
        post(&format!("Post {index:02}"), "draft", false, Some(&ann)).await?;
    }
    post("Findable", "published", false, Some(&ann)).await?;

    let edit = format!("/admin/authors/{}/edit", ann.id);

    let sorted = app.get(format!("{edit}?posts_sort=title&posts_page=2")).await;
    sorted
        .assert_inertia()
        .equals(
            "relations.0.table.sort",
            json!({ "column": "title", "direction": "asc" }),
        )
        .equals("relations.0.table.rows.current_page", 2)
        .equals("relations.0.table.rows.data.5.values.title", "Post 19")
        .equals("relations.0.table.rows.next_page_url", Value::Null)
        .has_count("relations.0.table.rows.data", 6);

    let searched = app
        .get(format!("{edit}?posts_search=findable&posts_filters[status]=published"))
        .await;
    searched
        .assert_inertia()
        .equals("relations.0.table.rows.total", 1)
        .equals("relations.0.table.search", "findable");

    // Unprefixed parameters belong to the host page, not the relation table.
    let ignored = app.get(format!("{edit}?search=nothing&sort=title&page=2")).await;
    ignored
        .assert_inertia()
        .equals("relations.0.table.rows.total", 21)
        .equals("relations.0.table.rows.current_page", 1)
        .equals("relations.0.table.search", Value::Null);

    // Pagination links carry the prefixed page name and keep the rest of the query string.
    let first = app.get(format!("{edit}?posts_sort=title")).await;
    first
        .assert_inertia()
        .satisfies::<String>("relations.0.table.rows.next_page_url", |url| {
            url.contains("posts_page=2") && url.contains("posts_sort=title")
        });

    Ok(())
}

#[laravel::test]
async fn a_resource_without_relations_has_an_empty_relation_list(app: Application) -> laravel::Result<()> {
    let post = post("Solo", "draft", false, None).await?;

    app.get(format!("/admin/posts/{}/edit", post.id))
        .await
        .assert_inertia()
        .equals("relations", json!([]));

    Ok(())
}

#[laravel::test]
async fn the_create_page_prefills_fields_from_the_query_string(app: Application) -> laravel::Result<()> {
    let ann = author("Ann").await?;

    let response = app
        .get(format!("/admin/posts/create?author_id={}&title=Hello", ann.id))
        .await;
    response
        .assert_inertia()
        .equals("values", json!({ "author_id": ann.id, "title": "Hello" }));

    let unknown = app
        .get("/admin/posts/create?author_id=999&nothing=1&status=archived")
        .await;
    unknown.assert_inertia().equals("values", json!({}));

    Ok(())
}
