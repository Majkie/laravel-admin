//! Kept in its own test binary: the query listener sees every query of the process, so the tests take turns.

mod tenancy_support;

use std::sync::Mutex;

use app::models::{Author, Country, Post, Tag, User};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_admin::tokens::AccessToken;
use laravel_admin::{AdminUser, Form, Panel, Resource, Table, TextColumn, TextInput};
use serde_json::json;
use tenancy_support::{build_raw, path_app, world};

static QUERIES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const NAV_BADGE: &str = "from `posts` where `posts`.`status` = ?";
const UNREAD: &str = "from `admin_notifications`";
const SAVED_VIEWS: &str = "from `admin_table_views`";

async fn take_turn() -> tokio::sync::MutexGuard<'static, ()> {
    let turn = TURN.lock().await;
    db::listen(|query| QUERIES.lock().unwrap().push(query.sql.to_string()));
    turn
}

fn queries() -> Vec<String> {
    std::mem::take(&mut *QUERIES.lock().unwrap())
        .into_iter()
        .map(|sql| sql.to_lowercase())
        .collect()
}

fn expect(page: &str, ran: &[String], statements: &[(&str, &str)]) {
    let mut unmatched: Vec<&String> = ran.iter().collect();
    for (why, needle) in statements {
        let Some(at) = unmatched.iter().position(|sql| sql.contains(needle)) else {
            panic!("{page}: no statement for {why} (`{needle}`) in {ran:#?}");
        };
        unmatched.remove(at);
    }
    assert!(
        unmatched.is_empty(),
        "{page}: statements nobody asked for: {unmatched:#?}"
    );
}

fn count_of(ran: &[String], needle: &str) -> usize {
    ran.iter().filter(|sql| sql.contains(needle)).count()
}

#[laravel::test]
async fn panel_pages_run_exactly_the_queries_their_features_need(app: Application) -> laravel::Result<()> {
    let _turn = take_turn().await;
    let user = User::factory().create().await?;
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    for index in 0..20 {
        create!(Post {
            title: format!("Post {index}"),
            author_id: ann.id
        })
        .await?;
    }
    let tag = create!(Tag { name: "rust" }).await?;
    let post = Post::query().first().await?.expect("a post exists");
    post.tags().attach(&tag).await?;
    create!(Country { name: "Land" }).await?;

    queries();
    app.get("/admin/countries").await.assert_inertia();
    expect(
        "an index with every table feature off, for a guest: the page and its count, beside the navigation badge",
        &queries(),
        &[
            ("the posts navigation badge", NAV_BADGE),
            ("the pagination total", "count(*) as `aggregate` from `countries`"),
            ("the page of rows", "select `countries`.* from `countries`"),
        ],
    );

    app.get("/admin/countries").acting_as(&user).await.assert_inertia();
    expect(
        "an index with every table feature off, for a user: saved views and the unread count join the guest's queries",
        &queries(),
        &[
            ("the posts navigation badge", NAV_BADGE),
            ("the unread notification count in the shell", UNREAD),
            ("the user's saved views of the table", SAVED_VIEWS),
            ("the pagination total", "count(*) as `aggregate` from `countries`"),
            ("the page of rows", "select `countries`.* from `countries`"),
        ],
    );

    app.get("/admin/posts").acting_as(&user).await.assert_inertia();
    expect(
        "the posts index with saved views",
        &queries(),
        &[
            ("the posts navigation badge", NAV_BADGE),
            ("the unread notification count in the shell", UNREAD),
            ("the user's saved views of the table", SAVED_VIEWS),
            ("the pagination total", "count(*) as `aggregate` from `posts`"),
            ("the page of rows", "select `posts`.* from `posts` order by"),
            (
                "the author column of the 15 rows, in one query",
                "select `authors`.* from `authors` where `id` in",
            ),
            (
                "the tags column of the 15 rows, in one query",
                "from `post_tag` inner join `tags`",
            ),
            (
                "the footer summary of the position column, total and page in one union",
                "union all",
            ),
        ],
    );

    app.get("/admin/authors").acting_as(&user).await.assert_inertia();
    let authors = queries();
    expect(
        "the soft-deleting authors index",
        &authors,
        &[
            ("the posts navigation badge", NAV_BADGE),
            ("the unread notification count in the shell", UNREAD),
            ("the user's saved views of the table", SAVED_VIEWS),
            (
                "the pagination total, without trashed rows",
                "count(*) as `aggregate` from `authors` where `authors`.`deleted_at` is null",
            ),
            (
                "the page of rows, without trashed rows",
                "select `authors`.* from `authors` where `authors`.`deleted_at` is null",
            ),
            (
                "the posts_count column of the page, grouped by author",
                "group by `author_id`",
            ),
        ],
    );

    app.get("/admin/posts/create").acting_as(&user).await.assert_inertia();
    expect(
        "the create page, a form with no options to load",
        &queries(),
        &[
            ("the posts navigation badge", NAV_BADGE),
            ("the unread notification count in the shell", UNREAD),
        ],
    );

    app.get(format!("/admin/posts/{}/edit", post.id))
        .acting_as(&user)
        .await
        .assert_inertia();
    expect(
        "the post edit page: the record, its selected tag keys, and one label query per relationship field",
        &queries(),
        &[
            ("the record", "select `posts`.* from `posts` where `posts`.`id` = ?"),
            ("the tag keys the record has", "select `tag_id` from `post_tag`"),
            ("the posts navigation badge", NAV_BADGE),
            ("the unread notification count in the shell", UNREAD),
            ("the selected author's label", "select `id`, `name` from `authors`"),
            ("the selected tags' labels", "select `id`, `name` from `tags`"),
        ],
    );

    app.get(format!("/admin/posts/{}", post.id))
        .acting_as(&user)
        .await
        .assert_inertia();
    expect(
        "the post view page: the record and its relations eager loaded",
        &queries(),
        &[
            ("the record", "select `posts`.* from `posts` where `posts`.`id` = ?"),
            (
                "the author entry",
                "select `authors`.*, `authors`.`id` as `laravel_through_key`",
            ),
            (
                "the tags entry",
                "select `tags`.*, `post_tag`.`post_id` as `laravel_through_key`",
            ),
            ("the posts navigation badge", NAV_BADGE),
            ("the unread notification count in the shell", UNREAD),
        ],
    );

    let page = app
        .get(format!("/admin/authors/{}/edit", ann.id))
        .acting_as(&user)
        .await
        .assert_inertia();
    let edit = queries();
    expect(
        "the author edit page with its posts relation, whose owner column is not looked up",
        &edit,
        &[
            (
                "the record",
                "select `authors`.* from `authors` where `authors`.`id` = ?",
            ),
            ("the posts navigation badge", NAV_BADGE),
            ("the unread notification count in the shell", UNREAD),
            (
                "the relation's pagination total",
                "count(*) as `aggregate` from `posts` where `author_id` = ?",
            ),
            (
                "the relation's page of posts",
                "select `posts`.* from `posts` where `author_id` = ?",
            ),
            (
                "the tags column of the relation's rows",
                "from `post_tag` inner join `tags`",
            ),
            ("the footer summary of the relation", "union all"),
        ],
    );
    assert_eq!(count_of(&edit, "from `authors` where `id` in"), 0, "{edit:#?}");
    page.reload_only(&["relations"]).await;
    expect(
        "reloading the relations: no shell queries, and the record is read to find the owner",
        &queries(),
        &[
            (
                "the owner record",
                "select `authors`.* from `authors` where `authors`.`id` = ?",
            ),
            (
                "the relation's pagination total",
                "count(*) as `aggregate` from `posts` where `author_id` = ?",
            ),
            (
                "the relation's page of posts",
                "select `posts`.* from `posts` where `author_id` = ?",
            ),
            (
                "the tags column of the relation's rows",
                "from `post_tag` inner join `tags`",
            ),
            ("the footer summary of the relation", "union all"),
        ],
    );

    app.get("/admin/-/search?q=post").acting_as(&user).await.assert_ok();
    expect(
        "the global search: one query per searchable resource and nothing from the shell",
        &queries(),
        &[
            ("posts", "select `posts`.* from `posts`"),
            ("authors", "select `authors`.* from `authors`"),
            ("tags", "select `tags`.* from `tags`"),
            ("countries", "select `countries`.* from `countries`"),
            ("cities", "select `cities`.* from `cities`"),
            ("products", "select `products`.* from `products`"),
        ],
    );

    let page = app.get("/admin").acting_as(&user).await.assert_inertia();
    expect(
        "the dashboard: the navigation badge, the unread count, and one count per resource card",
        &queries(),
        &[
            ("the posts navigation badge", NAV_BADGE),
            ("the unread notification count in the shell", UNREAD),
            ("the posts resource card", "count(*) as `aggregate` from `posts`"),
            ("the authors resource card", "count(*) as `aggregate` from `authors`"),
            ("the tags resource card", "count(*) as `aggregate` from `tags`"),
            ("the products resource card", "count(*) as `aggregate` from `products`"),
        ],
    );
    page.reload_only(&["widget_status_mix"]).await;
    expect(
        "reloading one lazy widget: only that widget's grouped count",
        &queries(),
        &[("the status mix doughnut", "group by `status`")],
    );

    Ok(())
}

#[laravel::test]
async fn mcp_tools_run_the_queries_of_the_page_without_the_footer(app: Application) -> laravel::Result<()> {
    let _turn = take_turn().await;
    let user = User::factory().create().await?;
    let secret = AccessToken::issue(user.id, "Claude").create().await?.plain_text;
    let post = create!(Post { title: "Post" }).await?;
    let call = |name: &str, arguments| {
        app.post("/admin/mcp")
            .header("Authorization", format!("Bearer {secret}"))
            .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } }))
    };
    call("list_records", json!({ "resource": "posts" })).await.assert_ok();

    queries();
    let listed = call("list_records", json!({ "resource": "posts" })).await;
    listed.assert_ok();
    assert_eq!(listed.json()["result"]["isError"], false);
    expect(
        "list_records: the token and its user, then the page and its count, with no footer summary",
        &queries(),
        &[
            ("the access token", "from `admin_access_tokens` where"),
            ("the token's user", "select `users`.* from `users`"),
            ("the pagination total", "count(*) as `aggregate` from `posts`"),
            ("the page of rows", "select `posts`.* from `posts` order by"),
            ("the tags column of the rows", "from `post_tag` inner join `tags`"),
        ],
    );

    queries();
    let fetched = call("get_record", json!({ "resource": "posts", "key": post.id.to_string() })).await;
    fetched.assert_ok();
    assert_eq!(fetched.json()["result"]["isError"], false, "{}", fetched.json());
    let ran = queries();
    assert_eq!(count_of(&ran, "from `admin_access_tokens`"), 1, "{ran:#?}");
    assert_eq!(count_of(&ran, "from `users`"), 1, "{ran:#?}");
    assert_eq!(count_of(&ran, "from `posts` where `posts`.`id` = ?"), 1, "{ran:#?}");
    assert!(
        ran.iter()
            .all(|sql| !sql.contains("admin_notifications") && !sql.contains("count(*)")),
        "get_record renders no shell: {ran:#?}"
    );

    Ok(())
}

#[laravel::test(app = path_app)]
async fn a_tenant_panel_resolves_the_tenant_with_one_query_per_request(app: Application) -> laravel::Result<()> {
    let _turn = take_turn().await;
    let world = world().await?;

    queries();
    app.get("/admin/acme/posts")
        .acting_as(&world.alice)
        .await
        .assert_inertia();
    let index = queries();
    assert_eq!(
        count_of(&index, "from `teams`"),
        1,
        "the user's teams answer the slug, the access check, and the switcher: {index:#?}"
    );
    expect(
        "a tenant index",
        &index,
        &[
            ("the user's teams: tenant resolution and the switcher", "from `teams`"),
            (
                "the posts navigation badge of the tenant",
                "`posts`.`team_id` = ? and `posts`.`status` = ?",
            ),
            ("the unread notification count in the shell", UNREAD),
            (
                "the pagination total of the tenant",
                "count(*) as `aggregate` from `posts` where `posts`.`team_id` = ?",
            ),
            (
                "the page of the tenant's rows",
                "select `posts`.* from `posts` where `posts`.`team_id` = ?",
            ),
            ("the author column of the rows", "select `authors`.* from `authors`"),
            ("the tags column of the rows", "from `post_tag` inner join `tags`"),
            ("the footer summary", "union all"),
        ],
    );

    app.get(format!("/admin/acme/posts/{}/edit", world.acme_post.id))
        .acting_as(&world.alice)
        .await
        .assert_inertia();
    let edit = queries();
    assert_eq!(count_of(&edit, "from `teams`"), 1, "{edit:#?}");

    app.get("/admin/acme").acting_as(&world.alice).await.assert_inertia();
    let dashboard = queries();
    assert_eq!(count_of(&dashboard, "from `teams`"), 1, "{dashboard:#?}");

    Ok(())
}

fn session_user_app() -> Application {
    build_raw(|panel: Panel| {
        panel
            .login::<User>()
            .database_notifications()
            .saved_views()
            .resource::<app::admin::PostResource>()
            .resource::<app::admin::CountryResource>()
    })
}

#[laravel::test(app = session_user_app)]
async fn a_signed_in_request_resolves_its_user_exactly_once(app: Application) -> laravel::Result<()> {
    let _turn = take_turn().await;
    let user = create!(User::factory() {
        email: "ada@example.com",
        password: "password",
    })
    .await?;
    let first = app.get("/admin/login").await;
    let signed_in = app
        .post("/admin/login")
        .with_cookies_from(&first)
        .form([("email", "ada@example.com"), ("password", "password")])
        .await;
    signed_in.assert_authenticated_as(&user);

    for path in ["/admin/countries", "/admin/posts/create", "/admin/posts", "/admin"] {
        queries();
        let response = app.get(path).with_cookies_from(&signed_in).await;
        response.assert_ok();
        let ran = queries();
        assert_eq!(
            count_of(&ran, "from `users`"),
            1,
            "{path}: the user is loaded once: {ran:#?}"
        );
        assert_eq!(count_of(&ran, UNREAD), 1, "{path}: {ran:#?}");
    }

    Ok(())
}

fn counting_user_app() -> Application {
    build_raw(|panel: Panel| {
        panel
            .guest()
            .user(|_| async move {
                let user = User::query().first().await?;
                Ok(user.map(|user| AdminUser::new(user.name).email(user.email).id(user.id)))
            })
            .database_notifications()
            .saved_views()
            .resource::<app::admin::PostResource>()
            .resource::<app::admin::CountryResource>()
    })
}

#[laravel::test(app = counting_user_app)]
async fn a_custom_user_loader_runs_once_per_request_even_when_the_page_asks_twice(
    app: Application,
) -> laravel::Result<()> {
    let _turn = take_turn().await;
    User::factory().create().await?;

    for path in ["/admin/countries", "/admin/posts", "/admin/posts/create"] {
        queries();
        app.get(path).await.assert_ok();
        let ran = queries();
        assert_eq!(
            count_of(&ran, "select `users`.* from `users`"),
            1,
            "{path}: the shell and the saved views share one user lookup: {ran:#?}"
        );
    }

    Ok(())
}

struct Plain;

#[laravel::input(fills = Country)]
#[validate(anyone)]
struct PlainInput {
    name: String,
}

impl Resource for Plain {
    type Model = Country;
    type Input = PlainInput;

    fn slug() -> String {
        "plains".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name"))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }
}

struct Opted;

impl Resource for Opted {
    type Model = Country;
    type Input = PlainInput;

    fn slug() -> String {
        "opteds".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name"))
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("name").sortable().searchable())
            .saved_views(false)
    }
}

fn opt_out_app() -> Application {
    build_raw(|panel: Panel| {
        panel
            .guest()
            .user(|_| async move {
                let user = User::query().first().await?;
                Ok(user.map(|user| AdminUser::new(user.name).email(user.email).id(user.id)))
            })
            .saved_views()
            .resource::<app::admin::CountryResource>()
            .resource::<Plain>()
            .resource::<Opted>()
    })
}

#[laravel::test(app = opt_out_app)]
async fn tables_with_nothing_to_save_or_opted_out_skip_the_saved_views_query(app: Application) -> laravel::Result<()> {
    let _turn = take_turn().await;
    User::factory().create().await?;

    for (path, saved) in [("/admin/countries", 1), ("/admin/plains", 0), ("/admin/opteds", 0)] {
        queries();
        app.get(path).await.assert_inertia();
        assert_eq!(count_of(&queries(), SAVED_VIEWS), saved, "{path}");
    }

    Ok(())
}
