use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::City;

#[model]
pub struct Country {
    pub id: i64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub cities: HasMany<City>,
}

#[factory(Country)]
pub struct CountryFactory;

impl CountryFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Country> {
        create!(Country {
            name: fake.unique().word(),
        })
    }
}
