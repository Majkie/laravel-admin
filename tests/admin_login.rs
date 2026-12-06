use app::http::middleware::HandleInertiaRequests;
use app::models::User;
use laravel::auth::ResetPasswordEmail;
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{inertia, model};
use laravel_admin::AdminServiceProvider;

laravel::db::migrations!(fn migrations = "database/migrations");

fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SESSION_DRIVER", "memory"),
            ("INERTIA_SSR", "false"),
            ("CACHE_STORE", "memory"),
            ("BCRYPT_ROUNDS", "4"),
            ("QUEUE_CONNECTION", "sync"),
        ])
        .with_migrations(migrations())
        .refresh_database()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(AdminServiceProvider::new(|panel| {
                panel
                    .name("Sign-in")
                    .login::<User>()
                    .password_reset()
                    .profile()
                    .registration()
                    .login_throttle(3)
            }));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .create()
}

async fn user() -> laravel::Result<User> {
    create!(User::factory() {
        email: "ada@example.com",
        password: "password",
    })
    .await
}

fn credentials<'a>(email: &'a str, password: &'a str) -> [(&'a str, &'a str); 2] {
    [("email", email), ("password", password)]
}

#[laravel::test(app = create)]
async fn guests_are_sent_to_the_login_page(app: Application) {
    app.get("/admin").await.assert_redirect_to("/admin/login");
    app.get("/admin")
        .json(serde_json::json!({}))
        .await
        .assert_unauthorized();
}

#[laravel::test(app = create)]
async fn the_login_page_names_the_panel(app: Application) {
    let response = app.get("/admin/login").await;
    response.assert_ok().assert_inertia().equals("panel.name", "Sign-in");
    assert_eq!(response.assert_inertia().page().component, "admin/auth/Login");
}

#[laravel::test(app = create)]
async fn users_sign_in_and_return_to_the_page_they_asked_for(app: Application) -> laravel::Result<()> {
    let user = user().await?;

    let first = app.get("/admin/profile").await;
    let response = app
        .post("/admin/login")
        .with_cookies_from(&first)
        .form(credentials("ada@example.com", "password"))
        .await;

    response
        .assert_redirect_to(laravel::url::to("/admin/profile"))
        .assert_authenticated_as(&user);
    app.get("/admin")
        .with_cookies_from(&response)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("admin.user.name", user.name.as_str())
        .equals("admin.user.logoutUrl", "/admin/logout")
        .equals("admin.user.profileUrl", "/admin/profile");
    Ok(())
}

#[laravel::test(app = create)]
async fn a_wrong_password_gives_a_generic_message(app: Application) -> laravel::Result<()> {
    user().await?;

    app.post("/admin/login")
        .from("/admin/login")
        .form(credentials("ada@example.com", "nope"))
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();
    app.post("/admin/login")
        .from("/admin/login")
        .form(credentials("nobody@example.com", "nope"))
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();
    Ok(())
}

#[laravel::test(app = create)]
async fn failed_attempts_are_throttled(app: Application) -> laravel::Result<()> {
    user().await?;

    for _ in 0..3 {
        app.post("/admin/login")
            .from("/admin/login")
            .form(credentials("ada@example.com", "nope"))
            .await
            .assert_redirect_back_with_errors(&["email"]);
    }
    let response = app
        .post("/admin/login")
        .from("/admin/login")
        .json(serde_json::json!({ "email": "ada@example.com", "password": "password" }))
        .await;

    response.assert_unprocessable().assert_guest();
    assert!(response.text().contains("Too many sign-in attempts"));
    Ok(())
}

#[laravel::test(app = create)]
async fn users_sign_out(app: Application) -> laravel::Result<()> {
    let user = user().await?;
    let signed_in = app
        .post("/admin/login")
        .form(credentials("ada@example.com", "password"))
        .await;

    let response = app.post("/admin/logout").with_cookies_from(&signed_in).await;

    response.assert_redirect_to("/admin/login").assert_guest();
    app.get("/admin")
        .with_cookies_from(&response)
        .await
        .assert_redirect_to("/admin/login");
    assert_eq!(user.email, "ada@example.com");
    Ok(())
}

#[laravel::test(app = create)]
async fn users_reset_their_password_from_an_emailed_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = user().await?;

    app.post("/admin/forgot-password")
        .form([("email", "ada@example.com")])
        .await
        .assert_redirect_to("/admin/forgot-password");
    app.post("/admin/forgot-password")
        .form([("email", "nobody@example.com")])
        .await
        .assert_redirect_to("/admin/forgot-password");

    let emails = mail.queued::<ResetPasswordEmail>();
    assert_eq!(emails.len(), 1);
    let email = emails[0].mailable();
    assert!(email.url.contains("/admin/reset-password/"));

    app.get(format!("/admin/reset-password/{}?email=ada%40example.com", email.token))
        .await
        .assert_ok()
        .assert_inertia()
        .equals("expired", false);

    app.post("/admin/reset-password")
        .form([
            ("token", email.token.as_str()),
            ("email", "ada@example.com"),
            ("password", "a-new-password"),
            ("password_confirmation", "a-new-password"),
        ])
        .await
        .assert_redirect_to("/admin/login");

    app.post("/admin/login")
        .form(credentials("ada@example.com", "a-new-password"))
        .await
        .assert_authenticated_as(&user);

    app.get(format!("/admin/reset-password/{}?email=ada%40example.com", email.token))
        .await
        .assert_inertia()
        .equals("expired", true);
    Ok(())
}

#[laravel::test(app = create)]
async fn a_bad_reset_token_is_rejected(app: Application) -> laravel::Result<()> {
    user().await?;

    app.post("/admin/reset-password")
        .from("/admin/reset-password/x")
        .form([
            ("token", "wrong"),
            ("email", "ada@example.com"),
            ("password", "a-new-password"),
            ("password_confirmation", "a-new-password"),
        ])
        .await
        .assert_redirect_back_with_errors(&["email"]);
    Ok(())
}

#[laravel::test(app = create)]
async fn users_update_their_profile(app: Application) -> laravel::Result<()> {
    let user = user().await?;
    create!(User::factory() { email: "taken@example.com" }).await?;

    app.get("/admin/profile")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("profile.values.email", "ada@example.com");

    app.put("/admin/profile")
        .acting_as(&user)
        .form([("name", "Ada Lovelace"), ("email", "Ada@Example.com")])
        .await
        .assert_redirect_to("/admin/profile");
    assert_eq!(User::find_or_fail(user.id).await?.name, "Ada Lovelace");

    app.put("/admin/profile")
        .acting_as(&user)
        .from("/admin/profile")
        .form([("name", "Ada"), ("email", "taken@example.com")])
        .await
        .assert_redirect_back_with_errors(&["email"]);

    app.put("/admin/profile")
        .acting_as(&user)
        .from("/admin/profile")
        .form([("name", "Ada"), ("email", "ada@example.com")])
        .await
        .assert_redirect_to("/admin/profile");
    Ok(())
}

#[laravel::test(app = create)]
async fn changing_the_password_needs_the_current_one(app: Application) -> laravel::Result<()> {
    let user = user().await?;

    app.put("/admin/profile/password")
        .acting_as(&user)
        .from("/admin/profile")
        .form([
            ("current_password", "wrong"),
            ("password", "a-new-password"),
            ("password_confirmation", "a-new-password"),
        ])
        .await
        .assert_redirect_back_with_errors(&["current_password"]);

    app.put("/admin/profile/password")
        .acting_as(&user)
        .form([
            ("current_password", "password"),
            ("password", "a-new-password"),
            ("password_confirmation", "a-new-password"),
        ])
        .await
        .assert_redirect_to("/admin/profile");

    app.post("/admin/login")
        .form(credentials("ada@example.com", "a-new-password"))
        .await
        .assert_authenticated_as(&user);
    Ok(())
}

#[laravel::test(app = create)]
async fn visitors_register_and_are_signed_in(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/admin/register")
        .form([
            ("name", "Grace"),
            ("email", "grace@example.com"),
            ("password", "a-long-password"),
            ("password_confirmation", "a-long-password"),
        ])
        .await;

    response.assert_redirect_to("/admin");
    let grace = User::first_where(User::email.eq("grace@example.com"))
        .await?
        .expect("registered");
    response.assert_authenticated_as(&grace);
    Ok(())
}
