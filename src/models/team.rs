use laravel::db::{self, col};
use laravel::http::Request;
use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use laravel_admin::Tenant;

use crate::models::User;

/// What the playground panel is scoped to: its posts, authors and tags belong to a team.
#[model]
pub struct Team {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub domain: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub users: BelongsToMany<User>,
}

impl Tenant for Team {
    fn slug_column() -> Option<&'static str> {
        Some("slug")
    }

    fn domain_column() -> Option<&'static str> {
        Some("domain")
    }

    async fn tenants(request: &Request) -> laravel::Result<Vec<Self>> {
        let Some(user) = signed_in(request).await? else {
            return Ok(Vec::new());
        };
        let teams = db::table("team_user")
            .select(["team_id"])
            .filter(col("user_id").eq(user.id));
        Team::query()
            .filter(col("id").is_in(teams))
            .order_by(Team::name.asc())
            .get()
            .await
    }

    /// The signed-in user joins the team they created.
    async fn registered(request: &Request, team: &Self) -> laravel::Result<()> {
        if let Some(user) = signed_in(request).await? {
            team.users().attach([&user]).await?;
        }
        Ok(())
    }
}

/// The playground panel is a guest panel with no login page, so in local development it acts as the first
/// user. Anywhere else, only a signed-in user has teams.
pub(crate) async fn signed_in(request: &Request) -> laravel::Result<Option<User>> {
    let user: Option<User> = request.user().await?;
    if user.is_none() && laravel::config().app.env.is_local() {
        return User::query().order_by(User::id.asc()).first().await;
    }
    Ok(user)
}

#[factory(Team)]
pub struct TeamFactory;

impl TeamFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Team> {
        create!(Team {
            name: fake.company(),
            slug: fake.unique().slug(),
        })
    }
}
