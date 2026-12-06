use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, model, update};
use laravel::time::Timestamp;

use crate::models::Team;

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub teams: BelongsToMany<Team>,
}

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

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}
