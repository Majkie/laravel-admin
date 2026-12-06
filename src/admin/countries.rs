use laravel::http::Request;
use laravel_admin::{Form, Relation, Resource, Select, Table, TextColumn, TextInput};

use crate::models::{City, Country};

pub struct CountryResource;

#[laravel::input(fills = Country)]
#[validate(anyone)]
pub struct CountryInput {
    pub name: String,
}

impl Resource for CountryResource {
    type Model = Country;
    type Input = CountryInput;

    fn scoped_to_tenant() -> bool {
        false
    }

    async fn show_in_navigation(_request: &Request) -> laravel::Result<bool> {
        Ok(false)
    }

    fn has_view() -> bool {
        true
    }

    async fn can_update(_request: &Request, country: &Country) -> laravel::Result<bool> {
        Ok(!country.name.starts_with("Locked"))
    }

    fn form(form: Form) -> Form {
        form.schema([TextInput::make("name").required().max_length(255)])
    }

    fn table(table: Table) -> Table {
        table.columns([
            TextColumn::make("id").label("ID").sortable(),
            TextColumn::make("name").sortable().searchable(),
        ])
    }

    fn relations() -> Vec<Relation> {
        vec![Relation::has_many::<CityResource>("country_id")]
    }
}

pub struct CityResource;

#[laravel::input(fills = City)]
#[validate(anyone)]
pub struct CityInput {
    pub name: String,
    pub country_id: i64,
}

impl Resource for CityResource {
    type Model = City;
    type Input = CityInput;

    fn scoped_to_tenant() -> bool {
        false
    }

    async fn show_in_navigation(_request: &Request) -> laravel::Result<bool> {
        Ok(false)
    }

    async fn can_view(_request: &Request, city: &City) -> laravel::Result<bool> {
        Ok(!city.name.starts_with("hidden"))
    }

    fn form(form: Form) -> Form {
        form.field(TextInput::make("name").required().max_length(255)).field(
            Select::make("country_id")
                .label("Country")
                .required()
                .relationship::<Country>("name"),
        )
    }

    fn table(table: Table) -> Table {
        table.columns([
            TextColumn::make("id").label("ID").sortable(),
            TextColumn::make("name").sortable().searchable(),
        ])
    }
}
