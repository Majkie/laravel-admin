# Authentication

A panel is protected by default. It has three modes.

| Mode | Configured with | Behavior |
| --- | --- | --- |
| Built-in pages | `panel.login::<User>()` | The panel serves login, logout and optional password reset, profile and registration pages, and redirects guests to its own login. |
| Your own login | nothing | Routes sit behind the framework's `Authenticate` middleware; the application provides the login. |
| Open | `panel.guest()` | No authentication. The playground's test panel and demo use this. |

```rust
panel
    .login::<User>()
    .password_reset()
    .profile()
    .registration()
    .login_throttle(5)
```

`password_reset`, `profile`, `registration`, `login_throttle` and `login_form` can be called in any order relative to `login`; a panel that uses one without `login::<User>()` panics when it boots, naming the method.

## The Account trait

`login::<U>()` needs a user model that implements `laravel_admin::Account` on top of `Authenticatable` and `Model`:

```rust
impl laravel_admin::Account for User {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn email(&self) -> String {
        self.email.clone()
    }

    async fn update_profile(&mut self, name: &str, email: &str) -> laravel::Result<()> {
        update!(self { name, email }).await?;
        Ok(())
    }

    async fn email_taken(email: &str, except: Option<&Self>) -> laravel::Result<bool> {
        let mut query = User::query().filter(User::email.eq(email));
        if let Some(user) = except {
            query = query.filter(User::id.ne(user.id));
        }
        query.exists().await
    }

    async fn register(name: &str, email: &str, password: &laravel::hash::Password) -> laravel::Result<Self> {
        create!(User { name, email, password }).await
    }
}
```

`register` is optional and defaults to a 404; implement it when you call `registration()`. The model must also be registered with the session guard: `auth.session::<model::Users<User>>()`.

`login` also installs the panel's user loader (so the sidebar, notifications and saved views know the user, with `AdminUser::id` set) and makes the model the owner of MCP access tokens.

## Pages and URLs

| Page | URLs | Enabled by |
| --- | --- | --- |
| Login | `GET/POST {path}/login` | `login` |
| Logout | `POST {path}/logout` | `login` |
| Forgot password, reset | `{path}/forgot-password`, `{path}/reset-password/{token}` | `password_reset()` |
| Profile (name, email, password change) | `GET/PUT {path}/profile`, `PUT {path}/profile/password` | `profile()` |
| Registration | `GET/POST {path}/register` | `registration()` |

After login the user returns to the page they asked for. The components are `admin/auth/Login`, `ForgotPassword`, `ResetPassword`, `Register` (rendered without the admin shell) and `admin/Profile`; replace any by creating the same file in your `resources/js/pages`.

### Login throttling

`login_throttle(n)` allows `n` attempts per minute per panel, email and IP (default 5). A further attempt gets the "too many attempts" message with the seconds to wait. Password-reset requests are limited too.

### Password reset

The reset email is sent through the application's mailer and is queued (`mail::to(..).queue(ResetPasswordEmail { .. })`), so run a queue worker, and with `MAIL_MAILER=log` the link is printed to the log. The link is `{path}/reset-password/{token}?email=..`. The panel never says whether an address has an account.

### Customizing the login form

```rust
panel.login::<User>().login_form(|form| form.field(TextInput::make("code").label("2FA code")))
```

The closure receives the default form (email, password, remember me) and returns the form to render. The submitted values are validated with that form's rules, but only `email`, `password` and `remember` are used to sign in: extra fields are validated, not checked against anything.

## Showing the user without built-in pages

```rust
panel.guest().user(|request| async move {
    let user: Option<User> = request.user().await?;
    Ok(user.map(|user| AdminUser::new(user.name).email(user.email).id(user.id)))
})
```

`AdminUser::new(name)` has `email`, `id`, `profile_url` and `logout_url` (the sidebar's "Log out" entry shows only with one). `login()` sets the last two for you.

## Authorization

Authentication only decides who reaches the panel. What a user may do is decided by the resource's `can_*` hooks, the pages' `can_view`, action `authorize` and the access token page gates. See [Resources](resources.md#authorization-hooks) and [Access tokens and activity log](access-tokens-and-activity-log.md).

## Gotchas

- Panels that share a user model share its session login: signing in to one panel signs the same account in to the other. Only the post-login redirect and the last-tenant keys are separate per panel.
- Throttling is per email and IP; it does not lock the account.
- `guest()` together with `login()` is rejected: `login()` gates the panel, so the panel panics at boot with a message asking you to drop `guest()`.
- The registration page creates users with whatever `Account::register` does: add your own approval step there if you need one.
