mod forms;
mod handlers;
mod middleware;
mod routes;

use std::future::Future;
use std::marker::PhantomData;
use std::sync::Arc;

use laravel::auth::Authenticatable;
use laravel::hash::Password;
use laravel::http::Request;
use laravel::prelude::Router;

use crate::form::Form;
use crate::panel::Panel;
use crate::panel::navigation::{AdminUser, user_loader};

pub(crate) use middleware::{INTENDED, RequireLogin};
pub(crate) use routes::claims;

pub trait Account: Authenticatable + laravel::model::Model {
    fn name(&self) -> String;

    fn email(&self) -> String;

    fn update_profile(&mut self, name: &str, email: &str) -> impl Future<Output = laravel::Result<()>> + Send;

    fn email_taken(email: &str, except: Option<&Self>) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn register(name: &str, email: &str, password: &Password) -> impl Future<Output = laravel::Result<Self>> + Send {
        let _ = (name, email, password);
        async { Err(laravel::abort(404)) }
    }
}

type FormHook = Arc<dyn Fn(Form) -> Form + Send + Sync>;

pub(crate) trait Installer: Send + Sync {
    fn guest_routes(&self, route: &mut Router, panel: &Arc<Panel>);

    fn protected_routes(&self, route: &mut Router, panel: &Arc<Panel>);

    /// Creates an account with [`Account::register`], for `make:admin-user`.
    fn create_account<'a>(
        &'a self,
        name: &'a str,
        email: &'a str,
        password: &'a str,
    ) -> crate::resource::BoxFuture<'a, laravel::Result<()>>;
}

struct Accounts<U>(PhantomData<fn() -> U>);

#[derive(Clone)]
pub(crate) struct AuthPages {
    installer: Option<Arc<dyn Installer>>,
    reset: bool,
    profile: bool,
    registration: bool,
    attempts: u32,
    throttled: bool,
    login_form: Option<FormHook>,
}

impl Default for AuthPages {
    fn default() -> Self {
        Self {
            installer: None,
            reset: false,
            profile: false,
            registration: false,
            attempts: 5,
            throttled: false,
            login_form: None,
        }
    }
}

impl AuthPages {
    pub(crate) fn decorate(&self, mut user: AdminUser, base: &str) -> AdminUser {
        if self.login_enabled() && user.logout_url.is_none() {
            user.logout_url = Some(format!("{base}/logout"));
        }
        if self.profile && user.profile_url.is_none() {
            user.profile_url = Some(format!("{base}/profile"));
        }
        user
    }

    pub(crate) fn login_enabled(&self) -> bool {
        self.installer.is_some()
    }

    pub(crate) fn installer(&self) -> Option<&Arc<dyn Installer>> {
        self.installer.as_ref()
    }
}

impl Panel {
    #[must_use]
    pub fn login<U: Account>(mut self) -> Self {
        self.auth.installer = Some(Arc::new(Accounts::<U>(PhantomData)));
        self.default_user(user_loader(|request: Arc<Request>| async move {
            routes::admin_user::<U>(&request).await
        }));
        self.mcp.default_owners::<U>();
        self
    }

    #[must_use]
    pub fn password_reset(mut self) -> Self {
        self.auth.reset = true;
        self
    }

    #[must_use]
    pub fn profile(mut self) -> Self {
        self.auth.profile = true;
        self
    }

    #[must_use]
    pub fn registration(mut self) -> Self {
        self.auth.registration = true;
        self
    }

    #[must_use]
    pub fn login_throttle(mut self, attempts_per_minute: u32) -> Self {
        self.auth.attempts = attempts_per_minute;
        self.auth.throttled = true;
        self
    }

    #[must_use]
    pub fn login_form(mut self, change: impl Fn(Form) -> Form + Send + Sync + 'static) -> Self {
        self.auth.login_form = Some(Arc::new(change));
        self
    }

    pub(crate) fn validate_auth(&self) {
        let auth = &self.auth;
        if auth.login_enabled() {
            assert!(
                !self.is_guest(),
                "the admin panel at `{}` calls both `login` and `guest`: `login` gates the panel behind its login page, \
                 so remove `guest` (use `guest` alone for a panel that is open to everyone)",
                self.base()
            );
            return;
        }
        for (used, method) in [
            (auth.reset, "password_reset"),
            (auth.profile, "profile"),
            (auth.registration, "registration"),
            (auth.throttled, "login_throttle"),
            (auth.login_form.is_some(), "login_form"),
        ] {
            assert!(
                !used,
                "the admin panel at `{}` calls `{method}` but never `login::<User>()`",
                self.base()
            );
        }
    }

    pub(crate) fn auth_enabled(&self) -> bool {
        self.auth.login_enabled()
    }

    pub(crate) fn auth_routes(&self, route: &mut Router, panel: &Arc<Panel>, guest: bool) {
        let Some(installer) = self.auth.installer() else { return };
        if guest {
            installer.guest_routes(route, panel);
        } else {
            installer.protected_routes(route, panel);
        }
    }

    pub(crate) fn login_url(&self) -> String {
        format!("{}/login", self.base())
    }
}
