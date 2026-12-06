use std::sync::Arc;

use laravel::auth::{Auth, Passwords, ResetPasswordEmail};
use laravel::hash::Password;
use laravel::head::{self, Head};
use laravel::http::{Redirect, Request, Response};
use laravel::inertia::{self, Props};
use laravel::mail;
use laravel::rate_limit::{self, Limit};
use laravel::validation::InvalidInput;
use serde_json::{Value, json};

use super::{Account, forms};
use crate::form::Form;
use crate::notification::Notification;
use crate::panel::Panel;
use crate::resource::render_with;

const RESET_REQUESTS_PER_MINUTE: u32 = 5;

fn page(panel: &Panel, component: &str, title: &str, props: Value) -> Response {
    let mut props = props;
    props["title"] = Value::from(title);
    crate::i18n::lang::localize(&mut props);
    head::merge(Head::new().title(props["title"].as_str().unwrap_or(title)));
    let mut page_props = Props::new();
    page_props.insert("panel", panel.auth_shell());
    for (key, value) in props.as_object().into_iter().flatten() {
        page_props.insert(key.clone(), value.clone());
    }
    panel.shell(&mut page_props);
    Response::new(inertia::render(component, page_props))
}

fn auth_form(form: Form, values: serde_json::Map<String, Value>, url: String, submit: &str) -> Value {
    let values = form.initial(&values);
    json!({ "form": form, "values": values, "action": { "url": url, "method": "post" }, "submitLabel": submit })
}

fn links(panel: &Panel) -> Value {
    json!({
        "login": panel.login_url(),
        "forgotPassword": panel.auth.reset.then(|| format!("{}/forgot-password", panel.base())),
        "register": panel.auth.registration.then(|| format!("{}/register", panel.base())),
    })
}

fn flash(title: &str) -> laravel::Result<()> {
    Notification::make()
        .title(crate::i18n::lang::label(title))
        .success()
        .send()?;
    Ok(())
}

fn invalid(field: &str, message: impl Into<String>) -> laravel::Error {
    InvalidInput::new()
        .with(field, crate::i18n::lang::label(&message.into()))
        .into()
}

fn lowercase(value: &str) -> String {
    value.trim().to_lowercase()
}

fn query(request: &Request, name: &str) -> Option<String> {
    request.uri().query().and_then(|query| {
        form_urlencoded::parse(query.as_bytes())
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    })
}

fn hooked(form: Form, hook: Option<&super::FormHook>) -> Form {
    match hook {
        Some(hook) => hook(form),
        None => form,
    }
}

pub(super) async fn show_login(panel: &Arc<Panel>, request: Request) -> laravel::Result<Response> {
    if request.authenticated().await? {
        return Ok(Response::new(Redirect::to(panel.dashboard_url())));
    }
    let form = hooked(forms::login(), panel.auth.login_form.as_ref());
    let mut props = auth_form(form, Default::default(), panel.login_url(), "Sign in");
    props["links"] = links(panel);
    Ok(page(panel, "admin/auth/Login", "Sign in", props))
}

pub(super) async fn login<U: Account>(
    panel: &Arc<Panel>,
    auth: Auth<U>,
    request: Request,
) -> laravel::Result<Redirect> {
    let form = hooked(forms::login(), panel.auth.login_form.as_ref());
    let values = form.validate(&request).await?;
    let email = lowercase(forms::value(&values, "email"));
    let password = Password::from(forms::value(&values, "password"));
    let remember = values.get("remember").and_then(Value::as_bool).unwrap_or(false);

    let limit = Limit::per_minute(panel.auth.attempts);
    let key = format!(
        "laravel-admin-login:{}:{}|{}|{}",
        panel.panel_id(),
        panel.base(),
        email,
        request.ip()
    );
    if let Err(blocked) = rate_limit::check(&key, limit).await? {
        let seconds = blocked.retry_after().as_secs().max(1);
        return Err(invalid(
            "email",
            crate::i18n::lang::trans_with("auth.too_many_attempts", [("seconds", seconds)]),
        ));
    }
    let Some(user) = auth.validate(&email, &password).await? else {
        rate_limit::hit(&key, limit).await?;
        return Err(invalid("email", "These credentials do not match our records."));
    };
    rate_limit::clear(&key).await?;

    let intended = request
        .session()
        .ok()
        .and_then(|session| session.pull::<String>(&panel.intended_key()));
    auth.login(&user).remember(remember).await?;
    Ok(Redirect::to(intended.unwrap_or_else(|| panel.dashboard_url())))
}

pub(super) async fn logout<U: Account>(panel: &Arc<Panel>, auth: Auth<U>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    inertia::clear_history()?;
    Ok(Redirect::to(panel.login_url()))
}

pub(super) fn show_forgot_password(panel: &Arc<Panel>) -> Response {
    let url = format!("{}/forgot-password", panel.base());
    let mut props = auth_form(forms::forgot_password(), Default::default(), url, "Email reset link");
    props["links"] = links(panel);
    page(panel, "admin/auth/ForgotPassword", "Forgot password", props)
}

pub(super) async fn send_reset_link<U: Account>(
    panel: &Arc<Panel>,
    passwords: Passwords<U>,
    request: Request,
) -> laravel::Result<Redirect> {
    let values = forms::forgot_password().validate(&request).await?;
    let email = lowercase(forms::value(&values, "email"));

    let key = format!("laravel-admin-reset:{}|{}", panel.base(), request.ip());
    if rate_limit::attempt(&key, Limit::per_minute(RESET_REQUESTS_PER_MINUTE))
        .await?
        .is_err()
    {
        return Err(invalid("email", "Too many requests. Try again in a minute."));
    }

    let base = panel.base().to_owned();
    passwords
        .send_reset_link_with(&email, async |user: U, token| {
            let encoded: String = form_urlencoded::byte_serialize(email.as_bytes()).collect();
            let url = laravel::url::to(&format!("{base}/reset-password/{token}?email={encoded}"));
            mail::to((user.email(), user.name()))
                .queue(ResetPasswordEmail { url, token })
                .await
        })
        .await?;

    flash("If that email address has an account, we have sent it a reset link.")?;
    Ok(Redirect::to(format!("{}/forgot-password", panel.base())))
}

pub(super) async fn show_reset_password<U: Account>(
    panel: &Arc<Panel>,
    passwords: Passwords<U>,
    token: String,
    request: Request,
) -> laravel::Result<Response> {
    let email = query(&request, "email").unwrap_or_default();
    let valid = passwords.validate(&email, &token).await?.is_some();
    let url = format!("{}/reset-password", panel.base());
    let mut props = auth_form(
        forms::reset_password(&token, &email),
        Default::default(),
        url,
        "Reset password",
    );
    props["links"] = links(panel);
    props["expired"] = json!(!valid);
    props["forgotUrl"] = json!(format!("{}/forgot-password", panel.base()));
    Ok(page(panel, "admin/auth/ResetPassword", "Reset password", props))
}

pub(super) async fn reset_password<U: Account>(
    panel: &Arc<Panel>,
    passwords: Passwords<U>,
    request: Request,
) -> laravel::Result<Redirect> {
    let values = forms::reset_password("", "").validate(&request).await?;
    let email = lowercase(forms::value(&values, "email"));
    let token = forms::value(&values, "token");
    passwords
        .reset(&email, token, &Password::from(forms::value(&values, "password")))
        .await?;
    flash("Your password has been reset. Sign in with the new one.")?;
    Ok(Redirect::to(panel.login_url()))
}

pub(super) async fn show_registration(panel: &Arc<Panel>, request: Request) -> laravel::Result<Response> {
    if request.authenticated().await? {
        return Ok(Response::new(Redirect::to(panel.dashboard_url())));
    }
    let form = forms::registration();
    let url = format!("{}/register", panel.base());
    let mut props = auth_form(form, Default::default(), url, "Create account");
    props["links"] = links(panel);
    Ok(page(panel, "admin/auth/Register", "Create account", props))
}

pub(super) async fn register<U: Account>(
    panel: &Arc<Panel>,
    auth: Auth<U>,
    request: Request,
) -> laravel::Result<Redirect> {
    let form = forms::registration();
    let values = form.validate(&request).await?;
    let email = lowercase(forms::value(&values, "email"));
    if U::email_taken(&email, None).await? {
        return Err(invalid("email", "This email address is already registered."));
    }
    let user = U::register(
        forms::value(&values, "name").trim(),
        &email,
        &Password::from(forms::value(&values, "password")),
    )
    .await?;
    auth.login(&user).await?;
    Ok(Redirect::to(panel.dashboard_url()))
}

pub(super) async fn show_profile<U: Account>(panel: &Arc<Panel>, request: Request) -> laravel::Result<Response> {
    let user = signed_in::<U>(&request).await?;
    let request = Arc::new(panel.enter_default(request).await?);
    let form = forms::profile();
    let values = serde_json::Map::from_iter([
        ("name".to_owned(), Value::from(user.name())),
        ("email".to_owned(), Value::from(user.email())),
    ]);
    let profile_url = format!("{}/profile", panel.base());
    let props = json!({
        "title": "Profile",
        "breadcrumbs": panel.breadcrumbs(Vec::new(), "Profile"),
        "profile": {
            "form": form,
            "values": form.initial(&values),
            "action": { "url": profile_url, "method": "put" },
        },
        "password": {
            "form": forms::password(),
            "values": {},
            "action": { "url": format!("{profile_url}/password"), "method": "put" },
        },
    });
    let page = render_with(panel, &request, "admin/Profile", props, Props::new()).await?;
    Ok(Response::new(page))
}

pub(super) async fn update_profile<U: Account>(panel: &Arc<Panel>, request: Request) -> laravel::Result<Redirect> {
    let mut user = signed_in::<U>(&request).await?;
    let form = forms::profile();
    let values = form.validate(&request).await?;
    let email = lowercase(forms::value(&values, "email"));
    if U::email_taken(&email, Some(&user)).await? {
        return Err(invalid("email", "This email address is already registered."));
    }
    user.update_profile(forms::value(&values, "name").trim(), &email)
        .await?;
    flash("Profile updated.")?;
    Ok(Redirect::to(format!("{}/profile", panel.base())))
}

pub(super) async fn update_password<U: Account>(
    panel: &Arc<Panel>,
    auth: Auth<U>,
    request: Request,
) -> laravel::Result<Redirect> {
    let values = forms::password().validate(&request).await?;
    if !auth
        .check_password(&Password::from(forms::value(&values, "current_password")))
        .await?
    {
        return Err(invalid("current_password", "The password is incorrect."));
    }
    auth.update_password(&Password::from(forms::value(&values, "password")))
        .await?;
    flash("Password updated.")?;
    Ok(Redirect::to(format!("{}/profile", panel.base())))
}

async fn signed_in<U: Account>(request: &Request) -> laravel::Result<U> {
    request.user::<U>().await?.ok_or_else(|| laravel::abort(401))
}
