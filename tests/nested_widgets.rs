//! Header widgets on a nested index: unscoped widgets are left out instead of showing the whole resource's numbers.

use app::admin::{AuthorInput, PostInput};
use app::http::middleware::HandleInertiaRequests;
use app::models::{Author, Post, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, Form, Relation, Resource, Stat, Table, TextColumn, TextInput, Widgets};

laravel::db::migrations!(fn migrations = "database/migrations");

/// Posts whose widgets count every post, whichever page shows them.
struct Posts;

impl Resource for Posts {
    type Model = Post;
    type Input = PostInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title"))
    }

    fn widgets() -> Option<Widgets> {
        Some(Widgets::new(|_| async {
            Ok(vec![Stat::make("Posts", Post::query().count().await?).into()])
        }))
    }
}

struct Authors;

impl Resource for Authors {
    type Model = Author;
    type Input = AuthorInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required())
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }

    fn relations() -> Vec<Relation> {
        vec![Relation::has_many::<Posts>("author_id").nested()]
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
                panel.guest().resource::<Posts>().resource::<Authors>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

#[laravel::test(app = create_app)]
async fn widgets_that_cannot_be_scoped_are_left_out_of_a_nested_index(app: Application) -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    create!(Post {
        title: "Ann's",
        author_id: ann.id
    })
    .await?;
    create!(Post { title: "Nobody's" }).await?;

    let top = app.get("/admin/posts").await.assert_inertia();
    top.deferred("default", &["widgets"])
        .load_deferred_props()
        .await
        .equals("widgets.0.props.value", 2);

    let nested = app
        .get(format!("/admin/authors/{}/posts", ann.id))
        .await
        .assert_inertia();
    nested.missing("widgets").has("table").equals("table.rows.total", 1);
    assert!(
        nested.page().metadata.deferred_props.is_empty(),
        "no widgets are fetched for the nested page"
    );

    Ok(())
}
