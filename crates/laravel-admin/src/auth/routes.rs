use std::sync::Arc;

use laravel::auth::{Auth, Passwords};
use laravel::http::Request;
use laravel::prelude::{Params, Router};
use serde::Deserialize;

use super::{Account, Accounts, Installer, handlers};
use crate::panel::Panel;
use crate::panel::navigation::AdminUser;

#[derive(Deserialize)]
struct TokenParams {
    token: String,
}

pub(crate) fn claims(panel: &Panel, guest: bool) -> Vec<(&'static str, String)> {
    let base = panel.base();
    let mut paths = Vec::new();
    if guest {
        paths.push(("get", format!("{base}/login")));
        paths.push(("post", format!("{base}/login")));
        if panel.auth.reset {
            paths.push(("get", format!("{base}/forgot-password")));
            paths.push(("post", format!("{base}/forgot-password")));
            paths.push(("get", format!("{base}/reset-password/{{token}}")));
            paths.push(("post", format!("{base}/reset-password")));
        }
        if panel.auth.registration {
            paths.push(("get", format!("{base}/register")));
            paths.push(("post", format!("{base}/register")));
        }
    } else {
        paths.push(("post", format!("{base}/logout")));
        if panel.auth.profile {
            paths.push(("get", format!("{base}/profile")));
            paths.push(("put", format!("{base}/profile")));
            paths.push(("put", format!("{base}/profile/password")));
        }
    }
    paths
}

impl<U: Account> Installer for Accounts<U> {
    fn create_account<'a>(
        &'a self,
        name: &'a str,
        email: &'a str,
        password: &'a str,
    ) -> crate::resource::BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let email = email.trim().to_lowercase();
            if U::email_taken(&email, None).await? {
                return Err(laravel::Error::msg(format!(
                    "the email address {email} is already registered"
                )));
            }
            U::register(name.trim(), &email, &laravel::hash::Password::from(password))
                .await
                .map(drop)
        })
    }

    fn guest_routes(&self, route: &mut Router, panel: &Arc<Panel>) {
        let base = panel.base().to_owned();
        route.get(&format!("{base}/login"), {
            let panel = Arc::clone(panel);
            move |request: Request| {
                let panel = Arc::clone(&panel);
                async move { handlers::show_login(&panel, request).await }
            }
        });
        route.post(&format!("{base}/login"), {
            let panel = Arc::clone(panel);
            move |auth: Auth<U>, request: Request| {
                let panel = Arc::clone(&panel);
                async move { handlers::login(&panel, auth, request).await }
            }
        });
        if panel.auth.reset {
            route.get(&format!("{base}/forgot-password"), {
                let panel = Arc::clone(panel);
                move || {
                    let panel = Arc::clone(&panel);
                    async move { handlers::show_forgot_password(&panel) }
                }
            });
            route.post(&format!("{base}/forgot-password"), {
                let panel = Arc::clone(panel);
                move |passwords: Passwords<U>, request: Request| {
                    let panel = Arc::clone(&panel);
                    async move { handlers::send_reset_link(&panel, passwords, request).await }
                }
            });
            route.get(&format!("{base}/reset-password/{{token}}"), {
                let panel = Arc::clone(panel);
                move |Params(params): Params<TokenParams>, passwords: Passwords<U>, request: Request| {
                    let panel = Arc::clone(&panel);
                    async move { handlers::show_reset_password(&panel, passwords, params.token, request).await }
                }
            });
            route.post(&format!("{base}/reset-password"), {
                let panel = Arc::clone(panel);
                move |passwords: Passwords<U>, request: Request| {
                    let panel = Arc::clone(&panel);
                    async move { handlers::reset_password(&panel, passwords, request).await }
                }
            });
        }
        if panel.auth.registration {
            route.get(&format!("{base}/register"), {
                let panel = Arc::clone(panel);
                move |request: Request| {
                    let panel = Arc::clone(&panel);
                    async move { handlers::show_registration(&panel, request).await }
                }
            });
            route.post(&format!("{base}/register"), {
                let panel = Arc::clone(panel);
                move |auth: Auth<U>, request: Request| {
                    let panel = Arc::clone(&panel);
                    async move { handlers::register(&panel, auth, request).await }
                }
            });
        }
    }

    fn protected_routes(&self, route: &mut Router, panel: &Arc<Panel>) {
        let base = panel.base().to_owned();
        route.post(&format!("{base}/logout"), {
            let panel = Arc::clone(panel);
            move |auth: Auth<U>| {
                let panel = Arc::clone(&panel);
                async move { handlers::logout(&panel, auth).await }
            }
        });
        if panel.auth.profile {
            route.get(&format!("{base}/profile"), {
                let panel = Arc::clone(panel);
                move |request: Request| {
                    let panel = Arc::clone(&panel);
                    async move { handlers::show_profile::<U>(&panel, request).await }
                }
            });
            route.put(&format!("{base}/profile"), {
                let panel = Arc::clone(panel);
                move |request: Request| {
                    let panel = Arc::clone(&panel);
                    async move { handlers::update_profile::<U>(&panel, request).await }
                }
            });
            route.put(&format!("{base}/profile/password"), {
                let panel = Arc::clone(panel);
                move |auth: Auth<U>, request: Request| {
                    let panel = Arc::clone(&panel);
                    async move { handlers::update_password(&panel, auth, request).await }
                }
            });
        }
    }
}

pub(super) async fn admin_user<U: Account>(request: &Arc<Request>) -> laravel::Result<Option<AdminUser>> {
    let Some(user) = request.user::<U>().await? else {
        return Ok(None);
    };
    let id = serde_json::to_value(user.auth_id())?;
    let id = id.as_str().map_or_else(|| id.to_string(), str::to_owned);
    Ok(Some(AdminUser::new(user.name()).email(user.email()).id(id)))
}
