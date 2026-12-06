use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    configure_with(false)
}

pub fn create_multi() -> Application {
    configure_multi().create()
}

pub fn configure_multi() -> ApplicationBuilder {
    prepare(crate::configure_multi())
}

/// The application with teams on the admin panel, whose URLs are `/admin/{team}/..`.
pub fn configure_tenant() -> ApplicationBuilder {
    configure_with(true)
}

pub fn create_tenant() -> Application {
    configure_tenant().create()
}

fn configure_with(tenancy: bool) -> ApplicationBuilder {
    prepare(crate::configure_with(tenancy))
}

fn prepare(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("FEATURE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("MAIL_MAILER", "log"),
            ("OTEL_SDK_DISABLED", "true"),
            ("QUEUE_CONNECTION", "sync"),
            ("SEARCH_ENGINE", "database"),
            ("SESSION_DRIVER", "memory"),
            ("SMS_SENDER", "log"),
            ("WORKFLOW_STORE", "memory"),
        ])
        .refresh_database()
}
