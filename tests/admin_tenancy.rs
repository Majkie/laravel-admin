//! Multitenancy: tenants in the URL, and every query of the panel limited to the tenant's rows.
//!
//! The panel under test has teams (`app::testing::create_tenant`): `/admin/{team}/..`. Alice belongs to
//! "Acme" and "Initech", Bob to "Globex". Each team owns a post, an author and a tag.

use app::admin::TagInput;
use app::http::middleware::HandleInertiaRequests;
use app::models::{Author, Country, Post, Tag, Team, User};
use laravel::http::Request;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{
    AdminServiceProvider, AdminUser, Form, Notification, Ownership, Resource, Select, Table, Tenant, TextColumn,
    TextInput,
};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

struct World {
    alice: User,
    bob: User,
    acme: Team,
    initech: Team,
    globex: Team,
    acme_post: Post,
    globex_post: Post,
    acme_author: Author,
    globex_author: Author,
    acme_tag: Tag,
    globex_tag: Tag,
}

async fn team(name: &str, slug: &str, members: &[&User]) -> laravel::Result<Team> {
    let team = create!(Team { name, slug }).await?;
    for member in members {
        team.users().attach(*member).await?;
    }
    Ok(team)
}

async fn world() -> laravel::Result<World> {
    let alice = User::factory().create().await?;
    let bob = User::factory().create().await?;
    let acme = team("Acme", "acme", &[&alice]).await?;
    let initech = team("Initech", "initech", &[&alice]).await?;
    let globex = team("Globex", "globex", &[&bob]).await?;

    let acme_author = create!(Author {
        name: "Acme Ann",
        email: "ann@acme.test",
        team_id: acme.id
    })
    .await?;
    let globex_author = create!(Author {
        name: "Globex Gus",
        email: "gus@globex.test",
        team_id: globex.id
    })
    .await?;
    let acme_tag = create!(Tag {
        name: "acme-tag",
        team_id: acme.id
    })
    .await?;
    let globex_tag = create!(Tag {
        name: "globex-tag",
        team_id: globex.id
    })
    .await?;
    let acme_post = create!(Post {
        title: "Acme post",
        team_id: acme.id,
        author_id: acme_author.id
    })
    .await?;
    let globex_post = create!(Post {
        title: "Globex post",
        team_id: globex.id,
        author_id: globex_author.id
    })
    .await?;

    Ok(World {
        alice,
        bob,
        acme,
        initech,
        globex,
        acme_post,
        globex_post,
        acme_author,
        globex_author,
        acme_tag,
        globex_tag,
    })
}

fn option_labels(response: &TestResponse) -> Vec<String> {
    response.json()["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["label"].as_str().unwrap().to_owned())
        .collect()
}

fn row_keys(response: &TestResponse) -> Vec<i64> {
    response
        .assert_inertia()
        .prop("table.rows.data")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .map(|row| row["key"].as_str().unwrap().parse().unwrap())
                .collect()
        })
        .unwrap_or_default()
}

// Resolving the tenant

#[laravel::test(app = app::testing::create_tenant)]
async fn the_panel_path_redirects_to_the_first_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("/admin")
        .acting_as(&world.alice)
        .await
        .assert_redirect_to("/admin/acme");
    app.get("/admin")
        .acting_as(&world.bob)
        .await
        .assert_redirect_to("/admin/globex");

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn a_user_without_tenants_is_sent_to_the_registration_page(app: Application) -> laravel::Result<()> {
    let nobody = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&nobody)
        .await
        .assert_redirect_to("/admin/new");
    // A guest has no teams either.
    app.get("/admin").await.assert_redirect_to("/admin/new");

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn an_unknown_or_forbidden_tenant_is_a_404_everywhere(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let post = world.globex_post.id;

    for url in [
        "/admin/nope".to_owned(),
        "/admin/nope/posts".to_owned(),
        "/admin/globex".to_owned(),
        "/admin/globex/posts".to_owned(),
        format!("/admin/globex/posts/{post}/edit"),
        format!("/admin/globex/posts/{post}"),
        "/admin/globex/posts/create".to_owned(),
        "/admin/globex/notifications".to_owned(),
        "/admin/globex/profile".to_owned(),
        format!("/admin/{}", world.globex.id),
    ] {
        app.get(&url).acting_as(&world.alice).await.assert_not_found();
    }
    // Forbidden writes are 404 too, before anything is read or changed.
    app.post("/admin/globex/posts")
        .acting_as(&world.alice)
        .form([("title", "Sneaky")])
        .await
        .assert_not_found();
    app.put(format!("/admin/globex/posts/{post}"))
        .acting_as(&world.alice)
        .form([("title", "Renamed")])
        .await
        .assert_not_found();
    app.delete(format!("/admin/globex/posts/{post}"))
        .acting_as(&world.alice)
        .await
        .assert_not_found();
    app.assert_database_has("posts", json!({ "id": post, "title": "Globex post" }))
        .await;
    app.assert_database_count("posts", 2).await;

    // A guest never gets in, and neither does a signed-in user with the id instead of the slug.
    app.get("/admin/acme/posts").await.assert_not_found();

    Ok(())
}

// What the pages carry

#[laravel::test(app = app::testing::create_tenant)]
async fn every_url_in_the_props_carries_the_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let response = app.get("/admin/acme").acting_as(&world.alice).await;
    response
        .assert_inertia()
        .equals("admin.path", "/admin/acme")
        .equals("admin.navigation.0.items.0.url", "/admin/acme")
        .equals("admin.navigation.1.items.0.url", "/admin/acme/posts")
        .equals("admin.tenant.current.slug", "acme")
        .equals("admin.tenant.current.name", "Acme")
        .equals("admin.tenant.current.url", "/admin/acme")
        .equals("admin.tenant.tenants.0.slug", "acme")
        .equals("admin.tenant.tenants.1.slug", "initech")
        .equals("admin.tenant.tenants.1.url", "/admin/initech")
        .equals("admin.tenant.registrationUrl", "/admin/new")
        .equals("admin.tenant.profileUrl", "/admin/acme/profile")
        .equals("admin.notifications.url", "/admin/acme/notifications")
        .equals("resources.0.url", "/admin/acme/posts");

    let response = app.get("/admin/acme/posts").acting_as(&world.alice).await;
    response
        .assert_inertia()
        .equals("resource.indexUrl", "/admin/acme/posts")
        .equals("resource.createUrl", "/admin/acme/posts/create")
        .equals(
            "breadcrumbs",
            json!([{ "label": "Dashboard", "url": "/admin/acme" }, { "label": "Posts", "url": null }]),
        )
        .equals("table.actionsUrl", "/admin/acme/posts/actions")
        .equals("admin.navigation.1.items.0.active", true);

    let edit = format!("/admin/acme/posts/{}/edit", world.acme_post.id);
    app.get(&edit)
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals(
            "action",
            json!({ "url": format!("/admin/acme/posts/{}", world.acme_post.id), "method": "put" }),
        )
        .equals("deleteUrl", format!("/admin/acme/posts/{}", world.acme_post.id));

    // The same user in another tenant: the same pages under the other prefix.
    app.get("/admin/initech/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("resource.indexUrl", "/admin/initech/posts")
        .equals("admin.tenant.current.slug", "initech");

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn redirects_after_saving_stay_in_the_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("/admin/acme/posts")
        .acting_as(&world.alice)
        .form([("title", "New one"), ("status", "draft")])
        .await
        .assert_redirect_to("/admin/acme/posts");
    app.put(format!("/admin/acme/posts/{}", world.acme_post.id))
        .acting_as(&world.alice)
        .form([("title", "Renamed"), ("status", "draft")])
        .await
        .assert_redirect_to("/admin/acme/posts");
    app.delete(format!("/admin/acme/posts/{}", world.acme_post.id))
        .acting_as(&world.alice)
        .await
        .assert_redirect_to("/admin/acme/posts");

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn the_last_tenant_is_remembered(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let visit = app.get("/admin/initech").acting_as(&world.alice).await;
    visit.assert_ok();
    app.get("/admin")
        .acting_as(&world.alice)
        .with_cookies_from(&visit)
        .await
        .assert_redirect_to("/admin/initech");
    // Without the session, the first tenant.
    app.get("/admin")
        .acting_as(&world.alice)
        .await
        .assert_redirect_to("/admin/acme");

    Ok(())
}

// Isolation of the reads

#[laravel::test(app = app::testing::create_tenant)]
async fn the_index_lists_only_the_tenants_rows(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    create!(Post {
        title: "Acme second",
        team_id: world.acme.id
    })
    .await?;
    create!(Post {
        title: "Initech only",
        team_id: world.initech.id
    })
    .await?;

    let acme = app.get("/admin/acme/posts").acting_as(&world.alice).await;
    acme.assert_inertia().equals("table.rows.total", 2);
    let keys = row_keys(&acme);
    assert!(keys.contains(&world.acme_post.id) && !keys.contains(&world.globex_post.id));

    app.get("/admin/initech/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("table.rows.total", 1);
    app.get("/admin/globex/posts")
        .acting_as(&world.bob)
        .await
        .assert_inertia()
        .equals("table.rows.total", 1);

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn search_sort_filters_and_pagination_stay_inside_the_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    for index in 0..20 {
        create!(Post {
            title: format!("Shared title {index}"),
            team_id: if index % 2 == 0 { world.acme.id } else { world.globex.id }
        })
        .await?;
    }

    // 10 of the 20 are Acme's, plus the seeded one; none of Globex's, however the table is asked.
    let first = app
        .get("/admin/acme/posts?search=Shared&sort=title")
        .acting_as(&world.alice)
        .await;
    first
        .assert_inertia()
        .equals("table.rows.total", 10)
        .has_count("table.rows.data", 10);
    let second = app
        .get("/admin/acme/posts?search=Shared&page=2&sort=-title")
        .acting_as(&world.alice)
        .await;
    second.assert_inertia().equals("table.rows.total", 10);
    app.get("/admin/acme/posts?filters[status]=draft")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("table.rows.total", 11);
    app.get("/admin/acme/posts?search=Globex")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("table.rows.total", 0);

    // The cursor-paginated tags table.
    app.get("/admin/acme/tags")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .has_count("table.rows.data", 1);
    app.get("/admin/acme/tags?search=globex")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .has_count("table.rows.data", 0);

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn another_tenants_records_are_not_found_by_guessing_ids(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let (post, author, tag) = (world.globex_post.id, world.globex_author.id, world.globex_tag.id);

    for url in [
        format!("/admin/acme/posts/{post}"),
        format!("/admin/acme/posts/{post}/edit"),
        format!("/admin/acme/posts/{post}/analytics"),
        format!("/admin/acme/authors/{author}/edit"),
        format!("/admin/acme/authors/{author}/posts"),
        format!("/admin/acme/authors/{author}/posts/create"),
        format!("/admin/acme/tags/{tag}/edit"),
    ] {
        app.get(&url).acting_as(&world.alice).await.assert_not_found();
    }

    app.put(format!("/admin/acme/posts/{post}"))
        .acting_as(&world.alice)
        .form([("title", "Hijacked"), ("status", "draft")])
        .await
        .assert_not_found();
    app.put(format!("/admin/acme/tags/{tag}"))
        .acting_as(&world.alice)
        .form([("name", "hijacked")])
        .await
        .assert_not_found();
    app.delete(format!("/admin/acme/posts/{post}"))
        .acting_as(&world.alice)
        .await
        .assert_not_found();
    app.delete(format!("/admin/acme/authors/{author}"))
        .acting_as(&world.alice)
        .await
        .assert_not_found();
    app.post(format!("/admin/acme/posts/{post}/form-state"))
        .acting_as(&world.alice)
        .json(json!({ "values": { "title": "x" }, "changed": ["title"] }))
        .await
        .assert_not_found();

    app.assert_database_has("posts", json!({ "id": post, "title": "Globex post" }))
        .await;
    app.assert_database_has("tags", json!({ "id": tag, "name": "globex-tag" }))
        .await;
    app.assert_database_has("authors", json!({ "id": author })).await;

    Ok(())
}

// Isolation of the options

#[laravel::test(app = app::testing::create_tenant)]
async fn relationship_options_list_only_the_tenants_rows(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let authors = app
        .get("/admin/acme/posts/options/author_id")
        .acting_as(&world.alice)
        .await;
    assert_eq!(option_labels(&authors), ["Acme Ann"]);
    let found = app
        .get("/admin/acme/posts/options/author_id?search=Globex")
        .acting_as(&world.alice)
        .await;
    assert!(option_labels(&found).is_empty());
    // `?ids=` looks the selected rows up, and does not know another tenant's.
    let ids = app
        .get(format!(
            "/admin/acme/posts/options/author_id?ids={}&ids={}",
            world.globex_author.id, world.acme_author.id
        ))
        .acting_as(&world.alice)
        .await;
    assert_eq!(option_labels(&ids), ["Acme Ann"]);

    // Many-to-many options.
    let tags = app.get("/admin/acme/posts/options/tags").acting_as(&world.alice).await;
    assert_eq!(option_labels(&tags), ["acme-tag"]);
    let globex = app
        .get(format!("/admin/acme/posts/options/tags?ids={}", world.globex_tag.id))
        .acting_as(&world.alice)
        .await;
    assert!(option_labels(&globex).is_empty());

    // A model no resource owns, such as the countries, is offered whole.
    create!(Country { name: "Netherlands" }).await?;
    let countries = app
        .get("/admin/acme/posts/options/country_id")
        .acting_as(&world.alice)
        .await;
    assert_eq!(option_labels(&countries), ["Netherlands"]);

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn the_filter_options_of_the_table_follow_the_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let authors = app
        .get("/admin/acme/posts/filter-options/author_id")
        .acting_as(&world.alice)
        .await;
    assert_eq!(option_labels(&authors), ["Acme Ann"]);

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn a_form_refuses_another_tenants_related_rows(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("/admin/acme/posts")
        .acting_as(&world.alice)
        .json(json!({ "title": "Forged", "status": "draft", "author_id": world.globex_author.id }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["author_id"]);
    app.post("/admin/acme/posts")
        .acting_as(&world.alice)
        .json(json!({ "title": "Forged", "status": "draft", "tags": [world.globex_tag.id] }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["tags"]);
    app.put(format!("/admin/acme/posts/{}", world.acme_post.id))
        .acting_as(&world.alice)
        .json(json!({ "title": "Forged", "status": "draft", "author_id": world.globex_author.id }))
        .await
        .assert_invalid(&["author_id"]);
    app.assert_database_missing("posts", json!({ "title": "Forged" })).await;

    // Its own rows are fine.
    app.post("/admin/acme/posts")
        .acting_as(&world.alice)
        .json(json!({ "title": "Fine", "status": "draft", "author_id": world.acme_author.id, "tags": [world.acme_tag.id] }))
        .await
        .assert_redirect_to("/admin/acme/posts");
    app.assert_database_has("posts", json!({ "title": "Fine", "team_id": world.acme.id }))
        .await;

    Ok(())
}

// Creating

#[laravel::test(app = app::testing::create_tenant)]
async fn a_create_belongs_to_the_tenant_whatever_the_body_says(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("/admin/acme/posts")
        .acting_as(&world.alice)
        .json(json!({ "title": "Mine", "status": "draft", "team_id": world.globex.id }))
        .await
        .assert_redirect_to("/admin/acme/posts");
    app.assert_database_has("posts", json!({ "title": "Mine", "team_id": world.acme.id }))
        .await;
    app.assert_database_missing("posts", json!({ "title": "Mine", "team_id": world.globex.id }))
        .await;

    // The same for an update: the record cannot move to another tenant.
    app.put(format!("/admin/acme/posts/{}", world.acme_post.id))
        .acting_as(&world.alice)
        .json(json!({ "title": "Still mine", "status": "draft", "team_id": world.globex.id }))
        .await
        .assert_redirect_to("/admin/acme/posts");
    app.assert_database_has(
        "posts",
        json!({ "id": world.acme_post.id, "title": "Still mine", "team_id": world.acme.id }),
    )
    .await;

    // Other resources, with the query-string forgery too.
    app.post("/admin/acme/authors?team_id=999")
        .acting_as(&world.alice)
        .json(json!({ "name": "New", "email": "new@acme.test", "team_id": world.globex.id }))
        .await
        .assert_redirect_to("/admin/acme/authors");
    app.assert_database_has("authors", json!({ "email": "new@acme.test", "team_id": world.acme.id }))
        .await;

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn the_tenant_column_is_not_a_form_field(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let create = app
        .get("/admin/acme/posts/create?team_id=7")
        .acting_as(&world.alice)
        .await;
    let page = create.assert_inertia();
    page.missing("values.team_id");
    let fields = page.prop("form").unwrap().to_string();
    assert!(!fields.contains("team_id"), "{fields}");

    let edit = app
        .get(format!("/admin/acme/posts/{}/edit", world.acme_post.id))
        .acting_as(&world.alice)
        .await;
    edit.assert_inertia().missing("values.team_id");

    Ok(())
}

// Bulk actions

#[laravel::test(app = app::testing::create_tenant)]
async fn bulk_actions_never_reach_another_tenants_rows(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let second = create!(Post {
        title: "Acme second",
        team_id: world.acme.id
    })
    .await?;

    // Guessed keys of the other tenant are skipped, as keys of missing records are.
    app.post("/admin/acme/posts/actions/delete_bulk")
        .acting_as(&world.alice)
        .from("/admin/acme/posts")
        .json(json!({ "keys": [world.globex_post.id, second.id] }))
        .await
        .assert_redirect_back();
    app.assert_database_has("posts", json!({ "id": world.globex_post.id }))
        .await;
    app.assert_database_missing("posts", json!({ "id": second.id })).await;

    // "Select all matching" covers the tenant's rows only.
    create!(Post {
        title: "Acme third",
        team_id: world.acme.id
    })
    .await?;
    app.post("/admin/acme/posts/actions/delete_bulk")
        .acting_as(&world.alice)
        .from("/admin/acme/posts")
        .json(json!({ "matching": { "filters": {} } }))
        .await
        .assert_redirect_back();
    app.assert_database_missing("posts", json!({ "team_id": world.acme.id }))
        .await;
    app.assert_database_has("posts", json!({ "id": world.globex_post.id }))
        .await;

    // A row action on another tenant's record is a missing record, as it is for a deleted one.
    app.post("/admin/acme/posts/actions/publish")
        .acting_as(&world.alice)
        .from("/admin/acme/posts")
        .json(json!({ "keys": [world.globex_post.id] }))
        .await
        .assert_not_found();
    app.assert_database_has("posts", json!({ "id": world.globex_post.id, "status": "draft" }))
        .await;
    app.post("/admin/globex/posts/actions/publish")
        .acting_as(&world.bob)
        .from("/admin/globex/posts")
        .json(json!({ "keys": [world.globex_post.id] }))
        .await
        .assert_redirect_back();
    app.assert_database_has("posts", json!({ "id": world.globex_post.id, "status": "published" }))
        .await;

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn a_header_action_acts_on_the_tenants_rows_only(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.post("/admin/acme/posts/actions/publish_all_drafts")
        .acting_as(&world.alice)
        .from("/admin/acme/posts")
        .json(json!({}))
        .await
        .assert_redirect_back();
    app.assert_database_has("posts", json!({ "id": world.acme_post.id, "status": "published" }))
        .await;
    app.assert_database_has("posts", json!({ "id": world.globex_post.id, "status": "draft" }))
        .await;

    Ok(())
}

// Relation tables and nested resources

#[laravel::test(app = app::testing::create_tenant)]
async fn nested_and_relation_tables_stay_inside_the_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    // A row of another tenant that points at this tenant's author, as stale data might.
    let stray = create!(Post {
        title: "Stray",
        team_id: world.globex.id,
        author_id: world.acme_author.id
    })
    .await?;

    let nested = app
        .get(format!("/admin/acme/authors/{}/posts", world.acme_author.id))
        .acting_as(&world.alice)
        .await;
    assert_eq!(row_keys(&nested), [world.acme_post.id]);
    nested.assert_inertia().equals(
        "resource.indexUrl",
        format!("/admin/acme/authors/{}/posts", world.acme_author.id),
    );

    let edit = app
        .get(format!("/admin/acme/authors/{}/edit", world.acme_author.id))
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    edit.has_count("relations.0.table.rows.data", 1);

    app.get(format!(
        "/admin/acme/authors/{}/posts/{}/edit",
        world.acme_author.id, stray.id
    ))
    .acting_as(&world.alice)
    .await
    .assert_not_found();

    // A many-to-many relation table lists the tenant's rows of the tag.
    app.get(format!("/admin/acme/tags/{}/edit", world.acme_tag.id))
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await
        .has_count("relations.0.table.rows.data", 0);

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn attaching_offers_and_accepts_only_the_tenants_rows(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    let base = format!("/admin/acme/tags/{}/relations/posts/actions", world.acme_tag.id);

    let options = app
        .get(format!("{base}/attach/options/ids"))
        .acting_as(&world.alice)
        .await;
    assert_eq!(option_labels(&options), ["Acme post"]);

    app.post(format!("{base}/attach"))
        .acting_as(&world.alice)
        .json(json!({ "data": { "ids": [world.globex_post.id] } }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["ids"]);
    app.assert_database_count("post_tag", 0).await;

    app.post(format!("{base}/attach"))
        .acting_as(&world.alice)
        .from(&format!("/admin/acme/tags/{}/edit", world.acme_tag.id))
        .json(json!({ "data": { "ids": [world.acme_post.id] } }))
        .await
        .assert_redirect_back();
    app.assert_database_count("post_tag", 1).await;

    // Another tenant's tag is not a parent to attach to.
    app.post(format!(
        "/admin/acme/tags/{}/relations/posts/actions/attach",
        world.globex_tag.id
    ))
    .acting_as(&world.alice)
    .json(json!({ "data": { "ids": [world.acme_post.id] } }))
    .await
    .assert_not_found();
    app.assert_database_count("post_tag", 1).await;

    Ok(())
}

// Widgets, counts and badges

#[laravel::test(app = app::testing::create_tenant)]
async fn counts_badges_and_widgets_cover_the_tenant_only(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    for _ in 0..3 {
        create!(Post {
            title: "More Globex",
            team_id: world.globex.id
        })
        .await?;
    }
    create!(Post {
        title: "More Acme",
        team_id: world.acme.id,
        status: "published"
    })
    .await?;

    let dashboard = app.get("/admin/acme").acting_as(&world.alice).await;
    dashboard
        .assert_inertia()
        // One draft of Acme's two posts.
        .equals("admin.navigation.1.items.0.badge", "1")
        .equals("resources.0.count", 2)
        .deferred("default", &["widgets"]);
    let page = dashboard.assert_inertia().load_deferred_props().await;
    page.equals("widgets.0.props.value", 2)
        .equals("widgets.1.props.value", 1);

    // The widgets above the posts table go through the scope the table gives them.
    let page = app
        .get("/admin/acme/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    page.equals("widgets.0.props.value", 1);

    // The widgets of another tenant count that tenant's rows.
    let page = app
        .get("/admin/globex")
        .acting_as(&world.bob)
        .await
        .assert_inertia()
        .load_deferred_props()
        .await;
    page.equals("widgets.0.props.value", 4);

    Ok(())
}

// The notifications inbox is the user's, under any tenant

#[laravel::test(app = app::testing::create_tenant)]
async fn the_notification_inbox_belongs_to_the_user_not_the_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    Notification::make().title("Hello Alice").send_to(&world.alice).await?;

    for url in ["/admin/acme/notifications", "/admin/initech/notifications"] {
        let inbox = app.get(url).acting_as(&world.alice).await;
        inbox.assert_ok();
        assert_eq!(inbox.json()["data"][0]["title"], "Hello Alice");
    }
    app.get("/admin/globex/notifications")
        .acting_as(&world.alice)
        .await
        .assert_not_found();

    Ok(())
}

// Registration and profile

#[laravel::test(app = app::testing::create_tenant)]
async fn a_user_registers_a_tenant_and_lands_in_it(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    let page = app.get("/admin/new").acting_as(&world.bob).await;
    page.assert_inertia()
        .equals("action", json!({ "url": "/admin/new", "method": "post" }))
        .equals("admin.tenant.current", Value::Null)
        .equals("admin.tenant.tenants.0.slug", "globex");

    app.post("/admin/new")
        .acting_as(&world.bob)
        .json(json!({ "name": "Hooli", "slug": "hooli" }))
        .await
        .assert_redirect_to("/admin/hooli");
    // `Tenant::registered` made the user a member, so the new tenant is theirs.
    app.get("/admin/hooli").acting_as(&world.bob).await.assert_ok();
    app.get("/admin/hooli").acting_as(&world.alice).await.assert_not_found();

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn the_profile_page_edits_the_current_tenant(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("/admin/acme/profile")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("action", json!({ "url": "/admin/acme/profile", "method": "put" }))
        .equals("values", json!({ "name": "Acme", "slug": "acme" }));

    app.put("/admin/acme/profile")
        .acting_as(&world.alice)
        .json(json!({ "name": "Acme Inc", "slug": "acme-inc" }))
        .await
        .assert_redirect_to("/admin/acme-inc/profile");
    app.assert_database_has(
        "teams",
        json!({ "id": world.acme.id, "name": "Acme Inc", "slug": "acme-inc" }),
    )
    .await;
    app.assert_database_has("teams", json!({ "id": world.initech.id, "name": "Initech" }))
        .await;
    app.assert_database_has("teams", json!({ "id": world.globex.id, "name": "Globex" }))
        .await;
    app.get("/admin/acme/profile")
        .acting_as(&world.alice)
        .await
        .assert_not_found();

    Ok(())
}

// Without tenancy

#[laravel::test]
async fn a_panel_without_tenants_is_unchanged(app: Application) -> laravel::Result<()> {
    create!(Post { title: "Anyone's" }).await?;

    app.get("/admin")
        .await
        .assert_inertia()
        .equals("admin.path", "/admin")
        .equals("admin.tenant", Value::Null)
        .equals("admin.navigation.1.items.0.url", "/admin/posts");
    app.get("/admin/posts")
        .await
        .assert_inertia()
        .equals("resource.indexUrl", "/admin/posts")
        .equals("table.rows.total", 1);
    app.get("/admin/new").await.assert_not_found();

    Ok(())
}

// Opting out, and other ownerships

struct Countries;

#[laravel::input(fills = Country)]
#[validate(anyone)]
struct CountryInput {
    name: String,
}

impl Resource for Countries {
    type Model = Country;
    type Input = CountryInput;

    fn without_tenant_scope() -> bool {
        true
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }
}

/// Reads the tenant in a hook.
struct Badged;

impl Resource for Badged {
    type Model = Tag;
    type Input = TagInput;

    fn slug() -> String {
        "badged".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }

    async fn navigation_badge(request: &Request) -> laravel::Result<Option<String>> {
        Ok(Team::current(request).map(|team| team.name.clone()))
    }
}

/// Posts that belong to the tenant through their author, and a field that reaches across tenants.
struct AuthoredPosts;

#[laravel::input(fills = Post)]
#[validate(anyone)]
struct AuthoredPostInput {
    title: String,
    author_id: Option<i64>,
}

impl Resource for AuthoredPosts {
    type Model = Post;
    type Input = AuthoredPostInput;

    fn slug() -> String {
        "authored".into()
    }

    fn tenant_ownership() -> Ownership {
        Ownership::through::<Author>("author_id", Ownership::auto())
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required())
            .field(Select::make("author_id").relationship::<Author>("name"))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title"))
    }
}

/// The same ownership, with a form that never mentions the author.
struct Blind;

impl Resource for Blind {
    type Model = Post;
    type Input = AuthoredPostInput;

    fn slug() -> String {
        "blind".into()
    }

    fn tenant_ownership() -> Ownership {
        AuthoredPosts::tenant_ownership()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title"))
    }
}

/// Offers every tenant's authors, with the opt-out.
struct Everyone;

impl Resource for Everyone {
    type Model = Post;
    type Input = AuthoredPostInput;

    fn slug() -> String {
        "everyone".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required()).field(
            Select::make("author_id")
                .relationship::<Author>("name")
                .without_tenant_scope(),
        )
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title"))
    }
}

fn custom_app() -> Application {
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
                    .tenant::<Team>()
                    .user(|request| async move {
                        let user: Option<User> = request.user().await?;
                        Ok(user.map(|user| AdminUser::new(user.name).id(user.id)))
                    })
                    .resource::<Countries>()
                    .resource::<Badged>()
                    .resource::<AuthoredPosts>()
                    .resource::<Everyone>()
                    .resource::<Blind>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

#[laravel::test(app = custom_app)]
async fn a_resource_can_opt_out_of_the_tenant_scope(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    create!(Country { name: "Netherlands" }).await?;
    create!(Country { name: "Belgium" }).await?;

    for (team, user) in [("acme", &world.alice), ("globex", &world.bob)] {
        app.get(format!("/admin/{team}/countries"))
            .acting_as(user)
            .await
            .assert_inertia()
            .equals("table.rows.total", 2);
    }
    // Creating one asks for no tenant column.
    app.post("/admin/acme/countries")
        .acting_as(&world.alice)
        .json(json!({ "name": "Germany" }))
        .await
        .assert_redirect_to("/admin/acme/countries");
    app.assert_database_count("countries", 3).await;

    Ok(())
}

#[laravel::test(app = custom_app)]
async fn hooks_read_the_tenant_of_the_request(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    app.get("/admin/acme")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("admin.navigation.0.items.2.badge", "Acme");
    app.get("/admin/initech")
        .acting_as(&world.alice)
        .await
        .assert_inertia()
        .equals("admin.navigation.0.items.2.badge", "Initech");

    Ok(())
}

#[laravel::test(app = custom_app)]
async fn rows_can_belong_to_the_tenant_through_a_parent(app: Application) -> laravel::Result<()> {
    let world = world().await?;
    // Posts with no tenant column of their own: the author decides.
    let kept = create!(Post {
        title: "By Ann",
        author_id: world.acme_author.id
    })
    .await?;
    create!(Post {
        title: "By Gus",
        author_id: world.globex_author.id
    })
    .await?;
    create!(Post { title: "By nobody" }).await?;

    let list = app.get("/admin/acme/authored").acting_as(&world.alice).await;
    assert_eq!(row_keys(&list), [kept.id, world.acme_post.id]);

    app.get(format!("/admin/acme/authored/{}/edit", world.globex_post.id))
        .acting_as(&world.alice)
        .await
        .assert_not_found();

    // The author select only offers the tenant's authors, and the server refuses a forged one.
    let options = app
        .get("/admin/acme/authored/options/author_id")
        .acting_as(&world.alice)
        .await;
    assert_eq!(option_labels(&options), ["Acme Ann"]);
    app.post("/admin/acme/authored")
        .acting_as(&world.alice)
        .json(json!({ "title": "Forged", "author_id": world.globex_author.id }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["author_id"]);
    // A parent the form does not even have a field for is checked by the server.
    app.post("/admin/acme/blind")
        .acting_as(&world.alice)
        .json(json!({ "title": "Forged", "author_id": world.globex_author.id }))
        .await
        .assert_not_found();
    app.assert_database_missing("posts", json!({ "title": "Forged" })).await;
    app.post("/admin/acme/authored")
        .acting_as(&world.alice)
        .json(json!({ "title": "Real", "author_id": world.acme_author.id }))
        .await
        .assert_redirect_to("/admin/acme/authored");
    app.assert_database_has("posts", json!({ "title": "Real" })).await;

    Ok(())
}

#[laravel::test(app = custom_app)]
async fn a_field_can_opt_out_of_the_tenant_scope(app: Application) -> laravel::Result<()> {
    let world = world().await?;

    // Both resources use the posts table, which `AuthoredPosts` owns through authors; the field's own
    // opt-out is about the authors it offers.
    let options = app
        .get("/admin/acme/everyone/options/author_id")
        .acting_as(&world.alice)
        .await;
    assert_eq!(option_labels(&options), ["Acme Ann", "Globex Gus"]);

    Ok(())
}

#[laravel::test]
async fn a_scoped_resource_without_its_tenant_column_fails_the_boot() {
    struct Lost;

    impl Resource for Lost {
        type Model = Country;
        type Input = CountryInput;

        fn form(form: Form) -> Form {
            form
        }

        fn table(table: Table) -> Table {
            table
        }
    }

    let boot = std::panic::catch_unwind(|| {
        Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([("SESSION_DRIVER", "memory"), ("CACHE_STORE", "memory")])
            .with_providers(|providers| {
                providers.add(AdminServiceProvider::new(|panel| {
                    panel.tenant::<Team>().resource::<Lost>()
                }));
            })
            .create()
    });
    assert!(boot.is_err());
}
