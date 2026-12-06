#![allow(dead_code)]

use app::admin::{AuthorResource, CountryResource, PostResource, TagResource, TeamResource};
use app::http::middleware::HandleInertiaRequests;
use app::models::{Author, Post, Tag, Team, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, AdminUser, Panel};

laravel::db::migrations!(fn migrations = "database/migrations");

pub struct World {
    pub alice: User,
    pub bob: User,
    pub acme: Team,
    pub initech: Team,
    pub globex: Team,
    pub acme_post: Post,
    pub globex_post: Post,
    pub acme_author: Author,
    pub globex_author: Author,
    pub acme_tag: Tag,
    pub globex_tag: Tag,
}

pub async fn team(name: &str, slug: &str, members: &[&User]) -> laravel::Result<Team> {
    let team = create!(Team { name, slug }).await?;
    for member in members {
        team.users().attach(*member).await?;
    }
    Ok(team)
}

pub async fn world() -> laravel::Result<World> {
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

pub fn build(configure: impl Fn(Panel) -> Panel + Send + Sync + 'static) -> Application {
    build_raw(configure_with(configure))
}

pub fn build_with_login(configure: impl Fn(Panel) -> Panel + Send + Sync + 'static) -> Application {
    build_raw(move |panel| {
        configure(panel)
            .login::<User>()
            .password_reset()
            .profile()
            .database_notifications()
            .access_tokens()
            .resource::<PostResource>()
            .resource::<AuthorResource>()
            .resource::<TagResource>()
            .resource::<CountryResource>()
    })
}

pub fn build_raw(configure: impl Fn(Panel) -> Panel + Send + Sync + 'static) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
            ("APP_ENV", "testing"),
            ("BCRYPT_ROUNDS", "4"),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(move |providers| {
            let configure = std::sync::Arc::new(configure);
            providers.add(AdminServiceProvider::new(move |panel| configure(panel)));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

fn configure_with(
    configure: impl Fn(Panel) -> Panel + Send + Sync + 'static,
) -> impl Fn(Panel) -> Panel + Send + Sync + 'static {
    move |panel| {
        configure(panel)
            .guest()
            .user(|request| async move {
                let user: Option<User> = request.user().await?;
                Ok(user.map(|user| AdminUser::new(user.name).email(user.email).id(user.id)))
            })
            .database_notifications()
            .access_tokens()
            .activity_log()
            .mcp_user::<User>()
            .resource::<PostResource>()
            .resource::<AuthorResource>()
            .resource::<TagResource>()
            .resource::<CountryResource>()
    }
}

pub fn path_app() -> Application {
    build(|panel| {
        panel
            .tenant::<Team>()
            .tenant_registration::<TeamResource>()
            .tenant_profile::<TeamResource>()
    })
}

pub fn domain_app() -> Application {
    build(|panel| {
        panel
            .tenant::<Team>()
            .tenant_domain("{tenant}.example.com")
            .tenant_registration::<TeamResource>()
            .tenant_profile::<TeamResource>()
    })
}
