use std::panic::{AssertUnwindSafe, catch_unwind};

use app::http::middleware::HandleInertiaRequests;
use app::models::User;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, Panel};

laravel::db::migrations!(fn migrations = "database/migrations");

fn build(configure: fn(Panel) -> Panel) -> Application {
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
            providers.add(AdminServiceProvider::new(configure));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

fn panic_message(configure: fn(Panel) -> Panel) -> String {
    let payload = catch_unwind(AssertUnwindSafe(|| drop(build(configure)))).expect_err("the panel should not boot");
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|message| (*message).to_owned()))
        .unwrap_or_default()
}

fn before_login(panel: Panel) -> Panel {
    panel
        .login_throttle(3)
        .registration()
        .password_reset()
        .profile()
        .login::<User>()
}

fn login_then_guest(panel: Panel) -> Panel {
    panel.login::<User>().guest()
}

fn guest_then_login(panel: Panel) -> Panel {
    panel.guest().login::<User>()
}

fn reset_without_login(panel: Panel) -> Panel {
    panel.password_reset()
}

fn throttle_without_login(panel: Panel) -> Panel {
    panel.login_throttle(2)
}

fn ordered() -> Application {
    build(before_login)
}

#[laravel::test(app = ordered)]
async fn login_options_may_come_before_login(app: Application) {
    app.get("/admin").await.assert_redirect_to("/admin/login");
    app.get("/admin/forgot-password").await.assert_ok();
    app.get("/admin/register").await.assert_ok();
}

#[test]
fn login_together_with_guest_is_rejected_in_either_order() {
    for configure in [login_then_guest, guest_then_login] {
        let message = panic_message(configure);
        assert!(message.contains("`login` and `guest`"), "{message}");
    }
}

#[test]
fn login_options_without_login_name_the_method() {
    assert!(panic_message(reset_without_login).contains("`password_reset`"));
    assert!(panic_message(throttle_without_login).contains("`login_throttle`"));
}
