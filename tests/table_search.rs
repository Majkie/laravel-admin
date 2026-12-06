use app::models::{Author, Post};
use laravel::axum::body::Body;
use laravel::axum::http;
use laravel::db::{self, col};
use laravel::http::Request;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel_admin::{FullTextSearch, Table, TextColumn};
use serde_json::Value;

fn titles(response: &TestResponse) -> Vec<String> {
    let inertia = response.assert_inertia();
    let rows = inertia
        .prop("table.rows.data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    rows.iter()
        .map(|row| row["values"]["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

async fn search(app: &Application, query: &str) -> Vec<String> {
    let response = app.get(format!("/admin/posts?{query}")).await;
    response.assert_ok();
    titles(&response)
}

async fn seed() -> laravel::Result<()> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    create!(Post {
        title: "Alpha notes",
        body: "Rust is a systems language",
        status: "published",
        author_id: ann.id
    })
    .await?;
    create!(Post {
        title: "Bravo story",
        body: "A tale of zebras and AND gates",
        status: "draft"
    })
    .await?;
    create!(Post {
        title: "Charlie guide",
        body: "Notes on the alphabet",
        status: "published",
        author_id: ann.id
    })
    .await?;
    create!(Post {
        title: "Delta e-mail",
        body: "C++ and Rust, 100% of the time",
        status: "draft"
    })
    .await?;
    Ok(())
}

#[laravel::test]
async fn full_text_search_finds_words_and_prefixes_in_every_indexed_column(app: Application) -> laravel::Result<()> {
    seed().await?;

    // A word of the title, a prefix of it, and any case.
    assert_eq!(search(&app, "search=bravo").await, ["Bravo story"]);
    assert_eq!(search(&app, "search=BRA").await, ["Bravo story"]);
    // A word that is only in the body, and a prefix of one.
    assert_eq!(search(&app, "search=zebras").await, ["Bravo story"]);
    assert_eq!(search(&app, "search=zebr").await, ["Bravo story"]);
    // Every word must match, in any column: one in the title, one in the body.
    assert_eq!(search(&app, "search=alpha%20systems").await, ["Alpha notes"]);
    assert!(search(&app, "search=alpha%20zebras").await.is_empty());
    // Prefix matching is on words, not on any substring: `lpha` is inside `Alpha` but starts no word.
    assert!(search(&app, "search=lpha").await.is_empty());
    // Searching nothing lists everything.
    assert_eq!(search(&app, "search=%20").await.len(), 4);

    Ok(())
}

#[laravel::test]
async fn full_text_search_treats_punctuation_and_operators_as_text(app: Application) -> laravel::Result<()> {
    seed().await?;

    // None of these is a syntax error in FTS5 syntax, and each searches for what was typed.
    for query in [
        "%22",
        "%22%22",
        "%22alpha",
        "alpha%22",
        "*",
        "alpha*",
        "**",
        "-",
        "-alpha",
        "AND",
        "OR",
        "NOT",
        "NEAR(",
        "(",
        ")",
        "alpha%20AND",
        "AND%20alpha",
        "alpha%20OR%20bravo",
        "alpha%20NOT%20bravo",
        "title:alpha",
        "body%3A",
        "%5Ealpha",
        "%27",
        "alpha%27",
        "%3B%20DROP%20TABLE%20posts%3B--",
        "%00",
        "%25",
        "_",
        "%5C",
        "%7B%7D",
        "%F0%9F%98%80",
    ] {
        let response = app.get(format!("/admin/posts?search={query}")).await;
        response.assert_ok();
    }

    assert_eq!(
        search(&app, "search=%22alpha%22&sort=title").await,
        ["Alpha notes", "Charlie guide"]
    );
    assert_eq!(
        search(&app, "search=alpha*&sort=title").await,
        ["Alpha notes", "Charlie guide"]
    );
    assert_eq!(
        search(&app, "search=-alpha&sort=title").await,
        ["Alpha notes", "Charlie guide"]
    );
    // `AND` is a word like any other: it is in one body, and does not combine `alpha` with `bravo`.
    assert_eq!(
        search(&app, "search=AND&sort=-title").await,
        ["Delta e-mail", "Bravo story"]
    );
    assert!(search(&app, "search=alpha%20AND%20bravo").await.is_empty());
    assert!(search(&app, "search=alpha%20OR%20bravo").await.is_empty());
    assert!(search(&app, "search=title:bravo").await.len() <= 1);
    assert_eq!(search(&app, "search=e-mail").await, ["Delta e-mail"]);
    // `C++` is tokenized as the word `c`, matched as a prefix, as FTS5 itself would read it.
    assert_eq!(
        search(&app, "search=C%2B%2B&sort=title").await,
        ["Charlie guide", "Delta e-mail"]
    );
    // Only punctuation has no words to find.
    for query in ["%22", "*", "-", "(", "%25", "%25%25"] {
        assert!(search(&app, &format!("search={query}")).await.is_empty(), "{query}");
    }

    Ok(())
}

#[laravel::test]
async fn full_text_search_combines_with_the_relationship_search_filters_and_sort(
    app: Application,
) -> laravel::Result<()> {
    seed().await?;

    // The author column still searches the author's name, next to the index: either finds the row.
    assert_eq!(
        search(&app, "search=ann&sort=title").await,
        ["Alpha notes", "Charlie guide"]
    );
    // The words of one search all go to the index, so a name and a title word are not two alternatives.
    assert!(search(&app, "search=ann%20notes").await.is_empty());
    assert_eq!(search(&app, "search=zebras&sort=title").await, ["Bravo story"]);

    // With filters and sorting.
    assert_eq!(
        search(&app, "search=notes&filters[status]=published&sort=-title").await,
        ["Charlie guide", "Alpha notes"]
    );
    assert_eq!(
        search(&app, "search=notes&filters[status]=draft").await,
        Vec::<String>::new()
    );
    assert_eq!(
        search(&app, "search=rust&sort=title").await,
        ["Alpha notes", "Delta e-mail"]
    );
    assert_eq!(
        search(&app, "search=rust&sort=-title").await,
        ["Delta e-mail", "Alpha notes"]
    );

    // The search stays in the pagination links.
    let page = app.get("/admin/posts?search=rust&sort=title").await;
    page.assert_inertia().equals("table.search", "rust");

    Ok(())
}

#[laravel::test]
async fn the_index_follows_the_posts_it_is_triggered_by(app: Application) -> laravel::Result<()> {
    seed().await?;
    let mut post = Post::query()
        .filter(Post::title.eq("Bravo story"))
        .first()
        .await?
        .expect("a post");

    update!(post {
        title: "Echo story",
        body: "Flamingos"
    })
    .await?;
    assert!(search(&app, "search=zebras").await.is_empty());
    assert_eq!(search(&app, "search=flamingos").await, ["Echo story"]);
    assert_eq!(search(&app, "search=echo").await, ["Echo story"]);

    // An update of a column the index does not hold does not touch it.
    update!(post { status: "published" }).await?;
    assert_eq!(search(&app, "search=flamingos").await, ["Echo story"]);

    db::table("posts").filter(col("id").eq(post.id)).delete().await?;
    assert!(search(&app, "search=flamingos").await.is_empty());
    assert!(search(&app, "search=echo").await.is_empty());

    Ok(())
}

fn request(query: &str) -> Request {
    let mut request = http::Request::new(Body::empty());
    *request.uri_mut() = format!("/posts?{query}").parse().expect("a valid URL");
    Request::from_http(request)
}

async fn titles_of(table: &Table, query: &str) -> laravel::Result<Vec<String>> {
    let data = table.load::<Post>(&request(query)).await?;
    Ok(data
        .rows
        .items()
        .iter()
        .map(|row| row.values["title"].as_str().unwrap_or_default().to_owned())
        .collect())
}

#[laravel::test]
async fn a_custom_search_builds_its_own_condition(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let table = Table::make()
        .column(TextColumn::make("title").sortable())
        .search_using(|term| col("title").eq(format!("{term} notes")));

    assert_eq!(titles_of(&table, "search=Alpha").await?, ["Alpha notes"]);
    assert!(titles_of(&table, "search=bravo").await?.is_empty());
    assert_eq!(titles_of(&table, "").await?.len(), 4);
    assert!(table.load::<Post>(&request("search=x")).await?.searchable);

    Ok(())
}

#[laravel::test]
async fn an_async_custom_search_can_look_ids_up_elsewhere(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let ann = Author::query().first().await?.expect("an author");
    let table = Table::make()
        .column(TextColumn::make("title").sortable())
        .column(
            TextColumn::make("author_id")
                .relationship::<Author>("name")
                .searchable(),
        )
        .search_using_async(|term| async move {
            // Stands in for a search service that answers with the ids of the matches.
            let ids: Vec<i64> = if term == "everything" {
                db::table("posts")
                    .select(["id"])
                    .get::<(i64,)>()
                    .await?
                    .into_iter()
                    .map(|(id,)| id)
                    .collect()
            } else {
                Vec::new()
            };
            Ok(col("id").is_in(ids))
        });

    assert_eq!(titles_of(&table, "search=everything&sort=-title").await?.len(), 4);
    assert!(titles_of(&table, "search=nothing").await?.is_empty());
    // Searchable relationship columns still apply next to a custom search.
    assert_eq!(
        titles_of(&table, &format!("search={}&sort=title", ann.name.to_lowercase())).await?,
        ["Alpha notes", "Charlie guide"]
    );

    Ok(())
}

#[laravel::test]
async fn a_full_text_search_without_its_sqlite_table_fails_loudly(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let missing = Table::make()
        .column(TextColumn::make("title"))
        .full_text_search(FullTextSearch::columns(["title"]));
    assert!(missing.load::<Post>(&request("search=alpha")).await.is_err());
    // Without a search term nothing is built, so the table still loads.
    assert!(missing.load::<Post>(&request("")).await.is_ok());

    let unsafe_name = Table::make()
        .column(TextColumn::make("title"))
        .full_text_search(FullTextSearch::columns(["title"]).fts5("posts_fts; DROP TABLE posts"));
    assert!(unsafe_name.load::<Post>(&request("search=alpha")).await.is_err());

    Ok(())
}
