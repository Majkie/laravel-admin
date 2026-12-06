use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Country;

#[model]
pub struct City {
    pub id: i64,
    pub country_id: i64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub country: BelongsTo<Country>,
}

#[factory(City)]
pub struct CityFactory;

impl CityFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<City> {
        create!(City {
            name: fake.unique().word(),
            country: Country::factory(),
        })
    }
}
