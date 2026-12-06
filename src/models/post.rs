use laravel::auth::policy;
use laravel::model::{BelongsTo, BelongsToMany, Faker, IntoCreate, create, factory, model, update};
use laravel::time::{Timestamp, civil};

use crate::models::{Author, Tag, User};

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub body: Option<String>,
    pub team_id: Option<i64>,
    pub author_id: Option<i64>,
    pub slug: Option<String>,
    pub feature_reason: Option<String>,
    pub country_id: Option<i64>,
    pub city_id: Option<i64>,
    pub published_at: Option<civil::Date>,
    pub keywords: Option<serde_json::Value>,
    pub cover: Option<String>,
    pub attachments: Option<serde_json::Value>,
    pub summary: Option<String>,
    pub notes: Option<String>,
    #[default]
    pub sort_order: i64,
    #[default]
    pub status: String,
    #[default]
    pub featured: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub author: BelongsTo<Option<Author>>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
}

impl Post {
    pub async fn publish(self) -> laravel::Result<()> {
        let mut post = self;
        update!(post { status: "published" }).await?;
        Ok(())
    }
}

pub struct PostPolicy;

#[policy]
impl PostPolicy {
    /// Featured posts stay; guests are judged too, since the playground panel is open to them.
    pub fn delete(_user: Option<&User>, post: &Post) -> bool {
        !post.featured
    }
}

#[factory(Post)]
pub struct PostFactory;

impl PostFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Post> {
        create!(Post {
            title: fake.sentence(),
            body: fake.paragraph(),
        })
    }

    pub fn published(self) -> Self {
        self.state(|post, _| post.status("published"))
    }

    pub fn featured(self) -> Self {
        self.state(|post, _| post.featured(true))
    }
}
