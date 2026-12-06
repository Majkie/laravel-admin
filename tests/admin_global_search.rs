use app::models::{Author, City, Country, Post, Tag, Team, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn groups(response: &laravel::testing::TestResponse) -> Vec<Value> {
    response.json()["groups"].as_array().cloned().unwrap_or_default()
}

fn group<'a>(groups: &'a [Value], resource: &str) -> &'a Value {
    groups
        .iter()
        .find(|group| group["resource"] == resource)
        .unwrap_or_else(|| panic!("no group for {resource}: {groups:#?}"))
}

fn titles(group: &Value) -> Vec<String> {
    group["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["title"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test]
async fn the_panel_tells_the_browser_where_to_search(app: Application) -> laravel::Result<()> {
    app.get("/admin")
        .await
        .assert_inertia()
        .equals("admin.searchUrl", "/admin/-/search");

    Ok(())
}

#[laravel::test]
async fn results_are_grouped_by_resource_with_title_details_and_url(app: Application) -> laravel::Result<()> {
    let post = create!(Post {
        title: "Rustacean news"
    })
    .await?;
    create!(Post { title: "Other things" }).await?;
    let author = create!(Author {
        name: "Rusty Ann",
        email: "ann@example.com"
    })
    .await?;

    let response = app.get("/admin/-/search?q=rust").await;
    response.assert_ok();
    let found = groups(&response);

    assert_eq!(response.json()["query"], "rust");
    assert_eq!(found.len(), 2, "{found:#?}");
    let posts = group(&found, "posts");
    assert_eq!(posts["label"], "Posts");
    assert_eq!(titles(posts), ["Rustacean news"]);
    assert_eq!(posts["results"][0]["url"], format!("/admin/posts/{}", post.id));
    assert_eq!(posts["results"][0]["key"], post.id.to_string());
    let authors = group(&found, "authors");
    assert_eq!(titles(authors), ["Rusty Ann"]);
    assert_eq!(authors["results"][0]["url"], format!("/admin/authors/{}", author.id));
    assert_eq!(
        authors["results"][0]["details"],
        json!([{ "label": "Email", "value": "ann@example.com" }])
    );

    Ok(())
}

#[laravel::test]
async fn a_term_matches_the_titles_and_searchable_columns_of_every_resource(app: Application) -> laravel::Result<()> {
    create!(Tag { name: "gadget" }).await?;
    let country = create!(Country { name: "Gadgetland" }).await?;
    create!(City {
        name: "Gadget City",
        country_id: country.id
    })
    .await?;
    create!(Author {
        name: "Ann",
        email: "gadget@example.com"
    })
    .await?;

    let response = app.get("/admin/-/search?q=gadget").await;
    response.assert_ok();
    let mut resources: Vec<String> = groups(&response)
        .iter()
        .map(|group| group["resource"].as_str().unwrap().to_owned())
        .collect();
    resources.sort();

    assert_eq!(resources, ["authors", "cities", "countries", "tags"]);

    Ok(())
}

#[laravel::test]
async fn each_resource_returns_at_most_its_limit(app: Application) -> laravel::Result<()> {
    for index in 0..8 {
        create!(Post {
            title: format!("Limited {index}")
        })
        .await?;
    }

    let response = app.get("/admin/-/search?q=limited").await;
    response.assert_ok();

    assert_eq!(titles(group(&groups(&response), "posts")).len(), 5);

    Ok(())
}

#[laravel::test]
async fn short_or_empty_terms_search_nothing(app: Application) -> laravel::Result<()> {
    create!(Post { title: "Anything" }).await?;

    assert!(groups(app.get("/admin/-/search").await.assert_ok()).is_empty());
    assert!(groups(app.get("/admin/-/search?q=").await.assert_ok()).is_empty());
    assert!(groups(app.get("/admin/-/search?q=%20%20").await.assert_ok()).is_empty());

    Ok(())
}

#[laravel::test]
async fn like_wildcards_in_the_term_match_only_themselves(app: Application) -> laravel::Result<()> {
    create!(Author {
        name: "Fifty",
        email: "f@example.com"
    })
    .await?;
    create!(Author {
        name: "50% off",
        email: "o@example.com"
    })
    .await?;

    let response = app.get("/admin/-/search?q=50%25").await;
    response.assert_ok();

    assert_eq!(titles(group(&groups(&response), "authors")), ["50% off"]);

    Ok(())
}

#[laravel::test]
async fn records_the_resource_policy_denies_are_left_out(app: Application) -> laravel::Result<()> {
    let country = create!(Country { name: "Anywhere" }).await?;
    create!(City {
        name: "Visible Town",
        country_id: country.id
    })
    .await?;
    create!(City {
        name: "hidden Town",
        country_id: country.id
    })
    .await?;

    let response = app.get("/admin/-/search?q=town").await;
    response.assert_ok();

    assert_eq!(titles(group(&groups(&response), "cities")), ["Visible Town"]);

    Ok(())
}

#[laravel::test]
async fn denied_records_do_not_shrink_the_page_of_results(app: Application) -> laravel::Result<()> {
    let country = create!(Country { name: "Anywhere" }).await?;
    for index in 0..6 {
        create!(City {
            name: format!("Visible Town {index}"),
            country_id: country.id
        })
        .await?;
    }
    for index in 0..20 {
        create!(City {
            name: format!("hidden Town {index}"),
            country_id: country.id
        })
        .await?;
    }

    let response = app.get("/admin/-/search?q=town").await;
    response.assert_ok();

    let found = titles(group(&groups(&response), "cities"));
    assert_eq!(found.len(), 5, "{found:?}");
    assert!(found.iter().all(|title| title.starts_with("Visible")), "{found:?}");

    Ok(())
}

#[laravel::test(app = app::testing::create_tenant)]
async fn a_tenant_only_finds_its_own_rows(app: Application) -> laravel::Result<()> {
    let alice = User::factory().create().await?;
    let acme = create!(Team {
        name: "Acme",
        slug: "acme"
    })
    .await?;
    let globex = create!(Team {
        name: "Globex",
        slug: "globex"
    })
    .await?;
    acme.users().attach(&alice).await?;
    create!(Post {
        title: "Shared words here",
        team_id: acme.id
    })
    .await?;
    create!(Post {
        title: "Shared words there",
        team_id: globex.id
    })
    .await?;

    let response = app.get("/admin/acme/-/search?q=shared").acting_as(&alice).await;
    response.assert_ok();

    assert_eq!(titles(group(&groups(&response), "posts")), ["Shared words here"]);
    app.get("/admin/globex/-/search?q=shared")
        .acting_as(&alice)
        .await
        .assert_not_found();

    Ok(())
}
