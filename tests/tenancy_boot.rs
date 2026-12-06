use app::admin::CountryInput;
use app::models::{Author, Country, Post, Team};
use laravel::testing::prelude::*;
use laravel_admin::{AdminServiceProvider, Form, Ownership, Panel, Resource, Select, Table, TextColumn, TextInput};

#[laravel::input(fills = Post)]
#[validate(anyone)]
struct PostTitle {
    title: String,
    author_id: Option<i64>,
}

struct Undeclared;

impl Resource for Undeclared {
    type Model = Country;
    type Input = CountryInput;

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name"))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }
}

struct Declared;

impl Resource for Declared {
    type Model = Country;
    type Input = CountryInput;

    fn tenant_ownership() -> Ownership {
        Ownership::shared()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name"))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }
}

struct OffersAuthors;

impl Resource for OffersAuthors {
    type Model = Post;
    type Input = PostTitle;

    fn slug() -> String {
        "offers-authors".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title"))
            .field(Select::make("author_id").relationship::<Author>("name"))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title"))
    }
}

struct OffersEveryonesAuthors;

impl Resource for OffersEveryonesAuthors {
    type Model = Post;
    type Input = PostTitle;

    fn slug() -> String {
        "offers-everyones-authors".into()
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("title")).field(
            Select::make("author_id")
                .relationship::<Author>("name")
                .without_tenant_scope(),
        )
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("title"))
    }
}

fn boot(configure: impl Fn(Panel) -> Panel + Send + Sync + 'static) -> Result<(), String> {
    let booted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([("SESSION_DRIVER", "memory"), ("CACHE_STORE", "memory")])
            .with_providers(|providers| {
                providers.add(AdminServiceProvider::new(configure));
            })
            .create()
    }));
    booted.map(drop).map_err(|payload| {
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|message| (*message).to_owned()))
            .unwrap_or_default()
    })
}

#[laravel::test]
async fn a_resource_that_is_not_tenant_data_must_say_so() {
    let message = boot(|panel| panel.tenant::<Team>().resource::<Undeclared>()).unwrap_err();
    assert!(message.contains("no column `team_id`"), "{message}");
    assert!(message.contains("scoped_to_tenant"), "{message}");

    assert_eq!(boot(|panel| panel.tenant::<Team>().resource::<Declared>()), Ok(()));
}

#[laravel::test]
async fn a_relationship_to_a_table_nobody_declares_fails_the_boot() {
    let message = boot(|panel| panel.tenant::<Team>().resource::<OffersAuthors>()).unwrap_err();
    assert!(message.contains("offers rows of `authors`"), "{message}");
    assert!(message.contains("without_tenant_scope"), "{message}");

    assert_eq!(
        boot(|panel| panel.tenant::<Team>().resource::<OffersEveryonesAuthors>()),
        Ok(())
    );
}

#[laravel::test]
async fn a_tenant_domain_needs_its_placeholder() {
    let message = boot(|panel| panel.tenant::<Team>().tenant_domain("example.com")).unwrap_err();
    assert!(message.contains("{tenant}"), "{message}");
}

#[laravel::test]
async fn a_panel_without_tenants_declares_nothing() {
    assert_eq!(
        boot(|panel| panel.resource::<Undeclared>().resource::<OffersAuthors>()),
        Ok(())
    );
}
