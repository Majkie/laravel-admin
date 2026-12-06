//! Reorderable rows: one batched write, limited to the rows the table lists and to what the policy allows.

use std::sync::Mutex;

use std::future::Future;

use app::http::middleware::HandleInertiaRequests;
use app::models::{Post, Team, User};
use laravel::db;
use laravel::http::Request;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, Form, Panel, Resource, Table, TextColumn, TextInput};
use serde_json::json;

laravel::db::migrations!(fn migrations = "database/migrations");

struct Locked;

#[laravel::input(fills = Post)]
#[validate(anyone)]
struct LockedInput {
    title: String,
}

impl Resource for Locked {
    type Model = Post;
    type Input = LockedInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title"))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title")).reorderable("sort_order")
    }

    fn can_update(_request: &Request, post: &Post) -> impl Future<Output = laravel::Result<bool>> + Send {
        let allowed = post.title != "Pinned";
        async move { Ok(allowed) }
    }
}

fn locked() -> Application {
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
            providers.add(AdminServiceProvider::new(|panel: Panel| {
                panel.guest().resource::<Locked>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

static WRITES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn writes() -> Vec<String> {
    std::mem::take(&mut *WRITES.lock().unwrap())
        .into_iter()
        .map(|sql| sql.to_lowercase())
        .filter(|sql| sql.starts_with("update") && sql.contains("then 20 when") && sql.contains("then 30 else"))
        .collect()
}

async fn titled(position: i64, title: &str) -> laravel::Result<Post> {
    create!(Post {
        title,
        sort_order: position
    })
    .await
}

async fn order() -> laravel::Result<Vec<String>> {
    Ok(Post::query()
        .order_by(Post::sort_order.asc())
        .get()
        .await?
        .into_iter()
        .map(|post| post.title)
        .collect())
}

#[laravel::test(app = app::testing::create)]
async fn the_page_trades_its_positions_in_one_update(app: Application) -> laravel::Result<()> {
    db::listen(|query| WRITES.lock().unwrap().push(query.sql.to_string()));
    let (a, b, c) = (titled(10, "A").await?, titled(20, "B").await?, titled(30, "C").await?);
    titled(40, "D").await?;

    let page = app.get("/admin/posts?sort=sort_order").await.assert_inertia();
    page.equals("table.reorder.column", "sort_order")
        .equals("table.reorder.enabled", true)
        .equals("table.reorder.url", "/admin/posts/actions/reorder");
    let other = app.get("/admin/posts?sort=-sort_order").await.assert_inertia();
    other.equals("table.reorder.enabled", false);
    let grouped = app
        .get("/admin/posts?sort=sort_order&group=status")
        .await
        .assert_inertia();
    grouped.equals("table.reorder.enabled", false);

    writes();
    app.post("/admin/posts/actions/reorder")
        .from("/admin/posts")
        .json(json!({ "keys": [c.id, a.id, b.id] }))
        .await
        .assert_redirect();
    let updates = writes();
    assert_eq!(updates.len(), 1, "{updates:#?}");
    assert!(updates[0].contains("case"), "{updates:#?}");
    assert_eq!(order().await?, ["C", "A", "B", "D"]);

    writes();
    app.post("/admin/posts/actions/reorder")
        .from("/admin/posts")
        .json(json!({ "keys": [c.id, a.id, b.id] }))
        .await
        .assert_redirect();
    assert!(writes().is_empty(), "an order that did not change writes nothing");
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn rows_that_share_a_position_are_numbered_in_the_new_order(app: Application) -> laravel::Result<()> {
    let (a, b, c) = (titled(0, "A").await?, titled(0, "B").await?, titled(0, "C").await?);

    app.post("/admin/posts/actions/reorder")
        .from("/admin/posts")
        .json(json!({ "keys": [b.id, c.id, a.id] }))
        .await
        .assert_redirect();

    assert_eq!(order().await?, ["B", "C", "A"]);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_row_moved_on_a_later_page_lands_between_its_neighbours(app: Application) -> laravel::Result<()> {
    let mut ids = Vec::new();
    for position in 0..20 {
        ids.push(titled(position * 10, &format!("P{position:02}")).await?.id);
    }
    let second_page: Vec<i64> = ids[15..].to_vec();
    let moved = [
        second_page[4],
        second_page[0],
        second_page[1],
        second_page[2],
        second_page[3],
    ];

    app.post("/admin/posts/actions/reorder")
        .from("/admin/posts")
        .json(json!({ "keys": moved }))
        .await
        .assert_redirect();

    let order = order().await?;
    assert_eq!(
        &order[..15],
        &(0..15).map(|n| format!("P{n:02}")).collect::<Vec<_>>()[..]
    );
    assert_eq!(&order[15..], ["P19", "P15", "P16", "P17", "P18"]);
    let positions: Vec<i64> = Post::query()
        .order_by(Post::sort_order.asc())
        .get()
        .await?
        .into_iter()
        .map(|post| post.sort_order)
        .collect();
    assert_eq!(
        positions[..15],
        (0..15).map(|n| n * 10).collect::<Vec<_>>()[..],
        "earlier pages keep their positions"
    );
    assert_eq!(
        positions[15..],
        [150, 160, 170, 180, 190],
        "the page trades the positions it held"
    );
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn positions_shared_with_another_page_are_renumbered_globally(app: Application) -> laravel::Result<()> {
    let a = titled(1, "A").await?;
    let b = titled(2, "B").await?;
    titled(2, "C").await?;
    titled(3, "D").await?;

    app.post("/admin/posts/actions/reorder")
        .from("/admin/posts")
        .json(json!({ "keys": [b.id, a.id] }))
        .await
        .assert_redirect();

    assert_eq!(order().await?, ["B", "A", "C", "D"]);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn a_malformed_or_foreign_order_is_refused(app: Application) -> laravel::Result<()> {
    let a = titled(10, "A").await?;
    let b = titled(20, "B").await?;

    for keys in [json!([]), json!([a.id, a.id]), json!([a.id, 999_999]), json!("nope")] {
        let response = app
            .post("/admin/posts/actions/reorder")
            .json(json!({ "keys": keys }))
            .await;
        assert!(
            [404, 422].contains(&response.status().as_u16()),
            "{keys}: {}",
            response.status()
        );
    }
    assert_eq!(order().await?, ["A", "B"]);
    let _ = b;
    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn reordering_never_touches_another_teams_rows(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    let acme = create!(Team {
        name: "Acme",
        slug: "acme"
    })
    .await?;
    let globex = create!(Team {
        name: "Globex",
        slug: "globex"
    })
    .await?;
    acme.users().attach(&alice).await?;
    let first = create!(Post {
        title: "One",
        team_id: acme.id,
        sort_order: 1
    })
    .await?;
    let second = create!(Post {
        title: "Two",
        team_id: acme.id,
        sort_order: 2
    })
    .await?;
    let foreign = create!(Post {
        title: "Foreign",
        team_id: globex.id,
        sort_order: 3
    })
    .await?;

    app.post("/admin/acme/posts/actions/reorder")
        .acting_as(&alice)
        .json(json!({ "keys": [second.id, first.id] }))
        .await
        .assert_redirect();
    let positions: Vec<(String, i64)> = Post::query()
        .order_by(Post::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|post| (post.title, post.sort_order))
        .collect();
    assert_eq!(
        positions,
        [("One".to_owned(), 2), ("Two".to_owned(), 1), ("Foreign".to_owned(), 3)]
    );

    let refused = app
        .post("/admin/acme/posts/actions/reorder")
        .acting_as(&alice)
        .json(json!({ "keys": [first.id, foreign.id] }))
        .await;
    assert!([404, 422].contains(&refused.status().as_u16()), "{}", refused.status());
    assert_eq!(Post::find(foreign.id).await?.map(|post| post.sort_order), Some(3));
    Ok(())
}

#[laravel::test(app = locked)]
async fn a_row_the_policy_forbids_updating_cannot_be_moved(app: Application) -> laravel::Result<()> {
    let free = titled(1, "Free").await?;
    let pinned = titled(2, "Pinned").await?;

    app.post("/admin/posts/actions/reorder")
        .json(json!({ "keys": [pinned.id, free.id] }))
        .await
        .assert_forbidden();

    assert_eq!(order().await?, ["Free", "Pinned"]);
    Ok(())
}
