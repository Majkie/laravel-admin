use laravel::db::seeder;
use laravel::model::create;

use crate::models::{Author, City, Country, Post, Tag, Team, User};

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    // User::factory().count(10).create().await?;

    let user = create!(User::factory() {
        name: "Admin",
        email: "admin@example.com",
    })
    .await?;

    for (country, cities) in [
        ("Netherlands", ["Amsterdam", "Rotterdam", "Utrecht"]),
        ("Belgium", ["Antwerp", "Brussels", "Ghent"]),
        ("Germany", ["Berlin", "Hamburg", "Munich"]),
    ] {
        let country = create!(Country { name: country }).await?;
        for name in cities {
            create!(City {
                name,
                country_id: country.id,
            })
            .await?;
        }
    }

    // Two teams, each with its own authors, tags and posts; the user belongs to both.
    for (name, slug) in [("Acme", "acme"), ("Globex", "globex")] {
        let team = create!(Team { name, slug }).await?;
        team.users().attach([&user]).await?;
        let team_id = team.id;

        let authors = Author::factory()
            .state(move |author, _| author.team_id(team_id))
            .count(4)
            .create()
            .await?;
        let tags = Tag::factory()
            .state(move |tag, _| tag.team_id(team_id))
            .count(6)
            .create()
            .await?;

        for (index, author) in authors.iter().enumerate() {
            let posts = || Post::factory().state(move |post, _| post.team_id(team_id));
            posts().for_(Post::author, author).count(6).create().await?;
            posts().for_(Post::author, author).published().count(4).create().await?;
            if index % 2 == 0 {
                posts()
                    .for_(Post::author, author)
                    .published()
                    .featured()
                    .count(2)
                    .create()
                    .await?;
            }
        }

        Post::factory()
            .state(move |post, _| post.team_id(team_id))
            .published()
            .count(3)
            .create()
            .await?;

        for (index, post) in Post::query()
            .filter(Post::team_id.eq(team_id))
            .get()
            .await?
            .iter()
            .enumerate()
        {
            post.tags()
                .attach([&tags[index % tags.len()], &tags[(index + 3) % tags.len()]])
                .await?;
        }
    }

    Ok(())
}
