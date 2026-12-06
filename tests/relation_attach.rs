//! Attaching and detaching the rows of a many-to-many relation table, such as a tag's posts.

use app::admin::{PostResource, TagInput};
use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, Tag, User};
use laravel::http::Request;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, Form, Relation, Resource, Table, TextColumn, TextInput};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

/// A tag resource where "Reader" may not update, and a frozen copy whose relation lists but never links.
struct Tags;

impl Resource for Tags {
    type Model = Tag;
    type Input = TagInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }

    async fn can_update(request: &Request, _tag: &Tag) -> laravel::Result<bool> {
        let user: Option<User> = request.user().await?;
        Ok(user.is_none_or(|user| user.name != "Reader"))
    }

    fn relations() -> Vec<Relation> {
        vec![Relation::belongs_to_many::<PostResource, _>(Tag::posts)]
    }
}

struct FrozenTags;

impl Resource for FrozenTags {
    type Model = Tag;
    type Input = TagInput;

    fn slug() -> String {
        "frozen-tags".into()
    }

    fn form(form: Form) -> Form {
        Tags::form(form)
    }

    fn table(table: Table) -> Table {
        Tags::table(table)
    }

    fn relations() -> Vec<Relation> {
        vec![Relation::belongs_to_many::<PostResource, _>(Tag::posts).read_only()]
    }
}

fn create_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| {
                panel
                    .guest()
                    .resource::<PostResource>()
                    .resource::<Tags>()
                    .resource::<FrozenTags>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

async fn tag(name: &str) -> laravel::Result<Tag> {
    create!(Tag { name }).await
}

async fn post(title: &str, tags: &[&Tag]) -> laravel::Result<Post> {
    let post = create!(Post { title }).await?;
    for tag in tags {
        post.tags().attach(*tag).await?;
    }
    Ok(post)
}

async fn linked(tag: &Tag) -> laravel::Result<Vec<String>> {
    let mut titles: Vec<String> = tag.posts().get().await?.into_iter().map(|post| post.title).collect();
    titles.sort();
    Ok(titles)
}

fn names(items: &Value) -> Vec<String> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap().to_owned())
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

// The relation table

#[laravel::test]
async fn the_relation_table_offers_attach_and_detach(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    let linked_post = post("Linked", &[&rust]).await?;
    post("Loose", &[]).await?;
    let base = format!("/admin/tags/{}/relations/posts/actions", rust.id);

    let response = app.get(format!("/admin/tags/{}/edit", rust.id)).await;
    let table = response.assert_inertia().prop("relations.0.table").cloned().unwrap();

    assert_eq!(table["actionsUrl"], json!(base));
    assert_eq!(names(&table["headerActions"]), ["attach"]);
    let attach = &table["headerActions"][0];
    assert_eq!(attach["label"], "Attach");
    assert_eq!(
        attach["confirmation"],
        json!({ "heading": "Attach posts", "description": null, "confirmLabel": "Attach" })
    );
    assert_eq!(attach["form"]["fields"][0]["type"], "multiselect");
    assert_eq!(attach["form"]["fields"][0]["label"], "Posts");
    assert_eq!(attach["form"]["fields"][0]["props"]["searchable"], true);
    assert_eq!(
        attach["form"]["fields"][0]["props"]["optionsUrl"],
        json!(format!("{base}/attach/options/ids"))
    );
    assert_eq!(names(&table["actions"]).last().map(String::as_str), Some("detach"));
    assert_eq!(
        names(&table["bulkActions"]).last().map(String::as_str),
        Some("detach_selected")
    );
    assert_eq!(
        table["actions"].as_array().unwrap().last().unwrap()["confirmation"]["confirmLabel"],
        "Detach"
    );

    let rows = table["rows"]["data"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["key"], json!(linked_post.id.to_string()));
    assert!(names(&rows[0]["actions"]).contains(&"detach".to_owned()));
    assert!(
        rows[0]["bulkActions"]
            .as_array()
            .unwrap()
            .contains(&json!("detach_selected"))
    );

    Ok(())
}

#[laravel::test]
async fn a_nested_has_many_relation_keeps_posting_its_actions_to_the_nested_pages(
    app: Application,
) -> laravel::Result<()> {
    // The playground's author posts are nested, so their table posts to the nested pages.
    let ann = create!(app::models::Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    app.get(format!("/admin/authors/{}/edit", ann.id))
        .await
        .assert_inertia()
        .equals(
            "relations.0.table.actionsUrl",
            format!("/admin/authors/{}/posts/actions", ann.id),
        );

    Ok(())
}

#[laravel::test(app = create_app)]
async fn a_read_only_relation_lists_without_attach_or_detach(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    post("Linked", &[&rust]).await?;
    let candidate = post("Loose", &[]).await?;

    let response = app.get(format!("/admin/frozen-tags/{}/edit", rust.id)).await;
    response.assert_ok();
    let table = response.assert_inertia().prop("relations.0.table").cloned().unwrap();
    assert_eq!(table["headerActions"], json!([]));
    assert!(!names(&table["actions"]).contains(&"detach".to_owned()));
    assert!(!names(&table["bulkActions"]).contains(&"detach_selected".to_owned()));
    assert_eq!(table["rows"]["total"], 1);

    let base = format!("/admin/frozen-tags/{}/relations/posts/actions", rust.id);
    app.post(format!("{base}/attach"))
        .json(json!({ "data": { "ids": [candidate.id] } }))
        .await
        .assert_not_found();
    app.post(format!("{base}/detach"))
        .json(json!({ "keys": [candidate.id] }))
        .await
        .assert_not_found();
    assert_eq!(linked(&rust).await?, ["Linked"]);

    Ok(())
}

// Attach

#[laravel::test]
async fn the_attach_dialog_offers_only_posts_that_are_not_linked_yet(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    post("Alpha linked", &[&rust]).await?;
    post("Alpha loose", &[]).await?;
    post("Beta loose", &[]).await?;
    let url = format!("/admin/tags/{}/relations/posts/actions/attach/options/ids", rust.id);

    assert_eq!(labels(&app.get(&url).await.json()), ["Alpha loose", "Beta loose"]);
    assert_eq!(
        labels(&app.get(format!("{url}?search=alpha")).await.json()),
        ["Alpha loose"]
    );

    app.get(format!(
        "/admin/tags/{}/relations/posts/actions/attach/options/nope",
        rust.id
    ))
    .await
    .assert_not_found();
    app.get("/admin/tags/999/relations/posts/actions/attach/options/ids")
        .await
        .assert_not_found();
    app.get(format!(
        "/admin/tags/{}/relations/nope/actions/attach/options/ids",
        rust.id
    ))
    .await
    .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn attaching_links_the_chosen_posts(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    let web = tag("Web").await?;
    post("Linked", &[&rust]).await?;
    let (first, second) = (post("First", &[&web]).await?, post("Second", &[]).await?);
    post("Untouched", &[]).await?;

    app.post(format!("/admin/tags/{}/relations/posts/actions/attach", rust.id))
        .from(&format!("/admin/tags/{}/edit", rust.id))
        .json(json!({ "data": { "ids": [first.id, second.id.to_string()] } }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Posts attached.");

    assert_eq!(linked(&rust).await?, ["First", "Linked", "Second"]);
    // The post keeps its other tag.
    assert_eq!(linked(&web).await?, ["First"]);
    app.assert_database_count("posts", 4).await;

    Ok(())
}

#[laravel::test]
async fn attaching_validates_the_choice(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    let already = post("Linked", &[&rust]).await?;
    let loose = post("Loose", &[]).await?;
    let url = format!("/admin/tags/{}/relations/posts/actions/attach", rust.id);

    app.post(&url)
        .json(json!({ "data": { "ids": [already.id] } }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["ids"]);
    app.post(&url)
        .json(json!({ "data": { "ids": [loose.id, loose.id + 1000] } }))
        .await
        .assert_invalid(&["ids"]);
    app.post(&url)
        .json(json!({ "data": { "ids": [] } }))
        .await
        .assert_invalid(&["ids"]);
    app.post(&url).json(json!({})).await.assert_invalid(&["ids"]);
    app.post(&url)
        .json(json!({ "keys": [loose.id], "data": { "ids": [loose.id] } }))
        .await
        .assert_not_found();

    assert_eq!(linked(&rust).await?, ["Linked"]);

    Ok(())
}

// Detach

#[laravel::test]
async fn detaching_unlinks_a_row_and_keeps_the_post(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    let web = tag("Web").await?;
    let both = post("Both", &[&rust, &web]).await?;
    post("Only rust", &[&rust]).await?;

    app.post(format!("/admin/tags/{}/relations/posts/actions/detach", rust.id))
        .from(&format!("/admin/tags/{}/edit", rust.id))
        .json(json!({ "keys": [both.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Posts detached.");

    assert_eq!(linked(&rust).await?, ["Only rust"]);
    assert_eq!(linked(&web).await?, ["Both"]);
    app.assert_database_count("posts", 2).await;

    Ok(())
}

#[laravel::test]
async fn detaching_selected_rows_skips_posts_that_are_not_linked(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    let (one, two) = (post("One", &[&rust]).await?, post("Two", &[&rust]).await?);
    let stranger = post("Stranger", &[]).await?;
    post("Three", &[&rust]).await?;
    let base = format!("/admin/tags/{}/relations/posts/actions", rust.id);

    // A post that is not in this table cannot be targeted through it.
    app.post(format!("{base}/detach"))
        .json(json!({ "keys": [stranger.id] }))
        .await
        .assert_not_found();

    app.post(format!("{base}/detach_selected"))
        .from(&format!("/admin/tags/{}/edit", rust.id))
        .json(json!({ "keys": [one.id, two.id, stranger.id] }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("notifications.0.title", "Posts detached. 1 of 3 skipped.");

    assert_eq!(linked(&rust).await?, ["Three"]);

    Ok(())
}

#[laravel::test]
async fn detaching_every_match_covers_only_this_tags_posts(app: Application) -> laravel::Result<()> {
    let rust = tag("Rust").await?;
    let web = tag("Web").await?;
    post("Alpha rust", &[&rust]).await?;
    post("Alpha web", &[&web]).await?;
    post("Beta rust", &[&rust]).await?;
    post("Alpha loose", &[]).await?;

    app.post(format!(
        "/admin/tags/{}/relations/posts/actions/detach_selected",
        rust.id
    ))
    .from(&format!("/admin/tags/{}/edit", rust.id))
    .json(json!({ "matching": { "search": "alpha" } }))
    .follow_redirects()
    .await
    .assert_inertia()
    .flash("notifications.0.title", "Posts detached.")
    .missing("notifications.0.body");

    assert_eq!(linked(&rust).await?, ["Beta rust"]);
    assert_eq!(linked(&web).await?, ["Alpha web"]);

    Ok(())
}

// Authorization

#[laravel::test(app = create_app)]
async fn linking_needs_the_parents_can_update(app: Application) -> laravel::Result<()> {
    let reader = create!(User {
        name: "Reader",
        email: "reader@example.com",
        password: "password",
    })
    .await?;
    let editor = create!(User {
        name: "Editor",
        email: "editor@example.com",
        password: "password",
    })
    .await?;
    let rust = tag("Rust").await?;
    let linked_post = post("Linked", &[&rust]).await?;
    let loose = post("Loose", &[]).await?;
    let base = format!("/admin/tags/{}/relations/posts/actions", rust.id);

    app.post(format!("{base}/attach"))
        .acting_as(&reader)
        .json(json!({ "data": { "ids": [loose.id] } }))
        .await
        .assert_forbidden();
    app.post(format!("{base}/detach"))
        .acting_as(&reader)
        .json(json!({ "keys": [linked_post.id] }))
        .await
        .assert_forbidden();
    app.post(format!("{base}/detach_selected"))
        .acting_as(&reader)
        .json(json!({ "matching": {} }))
        .await
        .assert_forbidden();
    app.get(format!("{base}/attach/options/ids"))
        .acting_as(&reader)
        .await
        .assert_forbidden();
    app.get(format!("/admin/tags/{}/edit", rust.id))
        .acting_as(&reader)
        .await
        .assert_forbidden();
    assert_eq!(linked(&rust).await?, ["Linked"]);

    app.post(format!("{base}/attach"))
        .from(&format!("/admin/tags/{}/edit", rust.id))
        .acting_as(&editor)
        .json(json!({ "data": { "ids": [loose.id] } }))
        .await
        .assert_redirect_back();
    assert_eq!(linked(&rust).await?, ["Linked", "Loose"]);

    Ok(())
}
