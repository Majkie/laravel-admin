use app::http::middleware::HandleInertiaRequests;
use app::models::User;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::{AdminServiceProvider, AdminUser, Panel};
use serde_json::{Value, json};

laravel::db::migrations!(fn migrations = "database/migrations");

fn app_with(configure: fn(Panel) -> Panel) -> Application {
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

fn alone(panel: Panel) -> Panel {
    panel.guest().locale("cs")
}

fn before_list(panel: Panel) -> Panel {
    panel.guest().locale("cs").locales(["en", "ar"])
}

fn preferring(panel: Panel) -> Panel {
    panel
        .guest()
        .locales(["en", "cs", "ar"])
        .user(|request| async move {
            let user: Option<User> = request.user().await?;
            Ok(user.map(|user| AdminUser::new(user.name).id(user.id)))
        })
        .locale_using(|user, _request| async move {
            Ok(match user.name.as_str() {
                "Czech" => Some("cs".to_owned()),
                "Unknown" => Some("xx".to_owned()),
                _ => None,
            })
        })
}

fn alone_app() -> Application {
    app_with(alone)
}

fn before_list_app() -> Application {
    app_with(before_list)
}

fn preferring_app() -> Application {
    app_with(preferring)
}

fn props(response: &TestResponse) -> Value {
    serde_json::to_value(&response.assert_inertia().page().props).unwrap()
}

fn codes(page: &Value) -> Vec<String> {
    page["admin"]["locales"]
        .as_array()
        .unwrap()
        .iter()
        .map(|locale| locale["code"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test(app = alone_app)]
async fn a_lone_locale_call_is_the_default_and_the_only_locale(app: Application) {
    let page = props(&app.get("/admin").await);
    assert_eq!(page["admin"]["locale"], "cs");
    assert_eq!(codes(&page), ["cs"]);
}

#[laravel::test(app = before_list_app)]
async fn the_default_locale_is_offered_whatever_the_call_order(app: Application) {
    let page = props(&app.get("/admin").await);
    assert_eq!(page["admin"]["locale"], "cs");
    assert_eq!(codes(&page), ["en", "ar", "cs"]);
}

#[laravel::test(app = preferring_app)]
async fn a_users_preference_beats_the_cookie(app: Application) -> laravel::Result<()> {
    let czech = create!(User::factory() { name: "Czech" }).await?;
    let switched = app
        .post("/admin/-/locale")
        .from("/admin")
        .json(json!({ "locale": "ar" }))
        .await;

    let page = props(&app.get("/admin").acting_as(&czech).with_cookies_from(&switched).await);
    assert_eq!(page["admin"]["locale"], "cs");

    let guest = props(&app.get("/admin").with_cookies_from(&switched).await);
    assert_eq!(guest["admin"]["locale"], "ar");
    Ok(())
}

#[laravel::test(app = preferring_app)]
async fn no_preference_or_an_unknown_one_leaves_the_cookie_in_charge(app: Application) -> laravel::Result<()> {
    let plain = User::factory().create().await?;
    let switched = app
        .post("/admin/-/locale")
        .from("/admin")
        .json(json!({ "locale": "ar" }))
        .await;
    let page = props(&app.get("/admin").acting_as(&plain).with_cookies_from(&switched).await);
    assert_eq!(page["admin"]["locale"], "ar");

    let unknown = create!(User::factory() { name: "Unknown" }).await?;
    let page = props(&app.get("/admin").acting_as(&unknown).with_cookies_from(&switched).await);
    assert_eq!(page["admin"]["locale"], "ar");
    Ok(())
}
