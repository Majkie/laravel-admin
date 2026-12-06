use laravel::foundation::ApplicationBuilder;
use laravel::inertia;
use laravel::testing::prelude::*;
use laravel_admin::{AdminServiceProvider, Page};

struct Shared;

impl inertia::Middleware for Shared {}

struct Hello;

impl Page for Hello {
    fn slug() -> String {
        "hello".into()
    }

    fn title() -> String {
        "Hello".into()
    }

    fn component() -> String {
        "admin/Hello".into()
    }
}

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("SESSION_DRIVER", "memory"), ("INERTIA_SSR", "false")])
}

fn open() -> Application {
    configure()
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| {
                panel.path("/").guest().page::<Hello>()
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(Shared));
            });
        })
        .create()
}

#[laravel::test(app = open)]
async fn a_guest_panel_can_live_at_the_root(app: Application) {
    app.get("/")
        .header("X-Inertia", "true")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("admin.path", "/");
    app.get("/hello")
        .header("X-Inertia", "true")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("title", "Hello")
        .equals("admin.navigation.0.items.1.active", true);
}

#[test]
#[should_panic(expected = "slug `hello`")]
fn duplicate_slugs_panic() {
    let _ = laravel_admin::Panel::default().page::<Hello>().page::<Hello>();
}
