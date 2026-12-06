use std::cmp::Ordering;

use app::models::{Author, Post};
use laravel::axum::body::Body;
use laravel::axum::http;
use laravel::http::Request;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel_admin::table::Rows;
use laravel_admin::{DateColumn, SelectFilter, Table, TableWidget, TextColumn};
use serde_json::{Value, json};

const PER_PAGE: u64 = 3;

fn request(query: &str) -> Request {
    let mut request = http::Request::new(Body::empty());
    *request.uri_mut() = format!("/posts?{query}").parse().expect("a valid URL");
    Request::from_http(request)
}

fn table() -> Table {
    Table::make()
        .cursor_paginate()
        .per_page(PER_PAGE)
        .columns([
            TextColumn::make("id").sortable(),
            TextColumn::make("title").sortable(),
            TextColumn::make("body").sortable(),
            TextColumn::make("author_id").relationship::<Author>("name").sortable(),
        ])
        .column(DateColumn::make("created_at").sortable())
}

struct Fixture {
    id: i64,
    title: &'static str,
    body: Option<&'static str>,
    author: Option<&'static str>,
}

/// Twelve posts with duplicate titles, duplicate and missing bodies, and posts without an author, so every
/// page boundary falls among equal and NULL sort values. All share one `created_at` second.
async fn seed() -> laravel::Result<Vec<Fixture>> {
    let ann = create!(Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    let bob = create!(Author {
        name: "Bob",
        email: "bob@example.com"
    })
    .await?;
    let rows = [
        ("b", Some("x"), Some("Ann")),
        ("a", None, Some("Ann")),
        ("b", Some("x"), None),
        ("c", Some("y"), Some("Bob")),
        ("a", None, Some("Bob")),
        ("b", Some("w"), Some("Ann")),
        ("d", None, None),
        ("a", Some("x"), Some("Bob")),
        ("c", Some("y"), Some("Ann")),
        ("b", None, None),
        ("a", Some("z"), Some("Ann")),
        ("d", Some("x"), Some("Bob")),
    ];
    let mut fixtures = Vec::new();
    for (title, body, author) in rows {
        let author_id = author.map(|name| if name == "Ann" { ann.id } else { bob.id });
        let post = create!(Post { title, body, author_id }).await?;
        fixtures.push(Fixture {
            id: post.id,
            title,
            body,
            author,
        });
    }
    Ok(fixtures)
}

/// The ids in the order of `value`, NULLs last, ties by id, as the table promises.
fn expected(fixtures: &[Fixture], value: impl Fn(&Fixture) -> Option<&'static str>, descending: bool) -> Vec<String> {
    let mut sorted: Vec<&Fixture> = fixtures.iter().collect();
    sorted.sort_by(|a, b| {
        match (value(a), value(b)) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) if descending => b.cmp(a),
            (Some(a), Some(b)) => a.cmp(b),
        }
        .then(a.id.cmp(&b.id))
    });
    sorted.iter().map(|fixture| fixture.id.to_string()).collect()
}

struct Page {
    keys: Vec<String>,
    next: Option<String>,
    previous: Option<String>,
}

async fn load(table: &Table, query: &str) -> laravel::Result<Page> {
    let data = table.load::<Post>(&request(query)).await?;
    let Rows::Cursor(page) = data.rows else {
        panic!("the table paginates by cursor");
    };
    Ok(Page {
        keys: page.data.iter().map(|row| row.key.clone()).collect(),
        next: page.next_cursor,
        previous: page.prev_cursor,
    })
}

/// Every page forward from the first, as lists of keys.
async fn forward(table: &Table, query: &str) -> laravel::Result<Vec<Vec<String>>> {
    let mut pages = Vec::new();
    let mut page = load(table, query).await?;
    assert!(page.previous.is_none(), "the first page has no previous page");
    loop {
        assert!(!page.keys.is_empty());
        assert!(page.keys.len() as u64 <= PER_PAGE);
        pages.push(page.keys.clone());
        let Some(next) = page.next else { return Ok(pages) };
        page = load(table, &format!("{query}&cursor={next}")).await?;
        assert!(page.previous.is_some(), "a later page links back");
        assert!(pages.len() < 20, "paging never ends");
    }
}

/// Every page backward from the last one, as lists of keys, last page first.
async fn backward(table: &Table, query: &str, last: &Page) -> laravel::Result<Vec<Vec<String>>> {
    let mut pages = vec![last.keys.clone()];
    let mut previous = last.previous.clone();
    while let Some(cursor) = previous {
        let page = load(table, &format!("{query}&cursor={cursor}")).await?;
        assert!(page.next.is_some(), "a page reached backwards links forward");
        pages.push(page.keys.clone());
        previous = page.previous;
        assert!(pages.len() < 20, "paging never ends");
    }
    Ok(pages)
}

async fn last_page(table: &Table, query: &str) -> laravel::Result<Page> {
    let mut page = load(table, query).await?;
    while let Some(next) = page.next.clone() {
        page = load(table, &format!("{query}&cursor={next}")).await?;
    }
    Ok(page)
}

#[laravel::test]
async fn walking_forward_and_back_yields_every_row_once_under_each_sort(_app: Application) -> laravel::Result<()> {
    let fixtures = seed().await?;
    let table = table();
    let by_title = |fixture: &Fixture| Some(fixture.title);
    let by_body = |fixture: &Fixture| fixture.body;
    let by_author = |fixture: &Fixture| fixture.author;

    let cases: Vec<(&str, Vec<String>)> = vec![
        ("sort=title", expected(&fixtures, by_title, false)),
        ("sort=-title", expected(&fixtures, by_title, true)),
        // A nullable column: NULLs come last in both directions.
        ("sort=body", expected(&fixtures, by_body, false)),
        ("sort=-body", expected(&fixtures, by_body, true)),
        // A relationship column sorts by the parent's label, NULL for posts without a parent.
        ("sort=author_id", expected(&fixtures, by_author, false)),
        ("sort=-author_id", expected(&fixtures, by_author, true)),
        // Every row shares one timestamp, so the key alone breaks the ties.
        ("sort=created_at", expected(&fixtures, |_| Some("same"), false)),
        // Without a sort, newest key first.
        ("", {
            let mut ids = expected(&fixtures, |_| Some("same"), false);
            ids.reverse();
            ids
        }),
    ];

    for (query, order) in cases {
        let pages = forward(&table, query).await?;
        let walked: Vec<String> = pages.iter().flatten().cloned().collect();
        assert_eq!(walked, order, "forward through `{query}`");
        assert_eq!(pages.len(), 4, "twelve rows, three to a page: `{query}`");

        let last = last_page(&table, query).await?;
        let mut back = backward(&table, query, &last).await?;
        back.reverse();
        assert_eq!(back, pages, "backward through `{query}`");
    }

    Ok(())
}

#[laravel::test]
async fn a_cursor_page_has_no_totals_and_links_to_its_neighbours(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let table = table().name("posts");

    let first = table.load::<Post>(&request("posts_sort=title&other=kept")).await?;
    let json = serde_json::to_value(&first)?;
    assert_eq!(json["params"]["cursor"], "posts_cursor");
    let rows = &json["rows"];
    assert_eq!(rows["mode"], "cursor");
    assert_eq!(rows["perPage"], 3);
    assert_eq!(rows["data"].as_array().map(Vec::len), Some(3));
    assert_eq!(rows["prevCursor"], Value::Null);
    assert_eq!(rows["prevUrl"], Value::Null);
    for total in ["total", "last_page", "current_page", "links"] {
        assert!(rows.get(total).is_none(), "a cursor page has no `{total}`");
    }
    let next = rows["nextUrl"].as_str().expect("a next page");
    assert!(next.starts_with("/posts?"), "{next}");
    assert!(
        next.contains("posts_sort=title") && next.contains("other=kept"),
        "{next}"
    );
    assert!(
        next.contains(&format!(
            "posts_cursor={}",
            rows["nextCursor"].as_str().unwrap_or_default()
        )),
        "{next}"
    );

    // Following the link lands on the second page and links both ways; the cursor is replaced, not repeated.
    let second = serde_json::to_value(table.load::<Post>(&request(next.trim_start_matches("/posts?"))).await?)?;
    assert!(second["rows"]["prevUrl"].is_string() && second["rows"]["nextUrl"].is_string());
    assert_eq!(
        second["rows"]["nextUrl"]
            .as_str()
            .unwrap_or_default()
            .matches("posts_cursor=")
            .count(),
        1
    );

    // The unprefixed `cursor` belongs to the host page, not to this table.
    let next = load(&table, &format!("posts_sort=title&cursor={}", "bogus")).await?;
    let again = load(&table, "posts_sort=title").await?;
    assert_eq!(next.keys, again.keys);

    Ok(())
}

#[laravel::test]
async fn a_bad_cursor_reads_as_the_first_page(_app: Application) -> laravel::Result<()> {
    let fixtures = seed().await?;
    let table = table();
    let first = load(&table, "sort=title").await?;
    let expected_first = expected(&fixtures, |fixture| Some(fixture.title), false)[..3].to_vec();
    assert_eq!(first.keys, expected_first);

    let encode = |value: Value| {
        // The same encoding the table uses: URL-safe base64 without padding.
        const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let bytes = value.to_string().into_bytes();
        let mut text = String::new();
        for chunk in bytes.chunks(3) {
            let group =
                chunk.iter().fold(0_u32, |group, byte| group << 8 | u32::from(*byte)) << (8 * (3 - chunk.len()));
            for index in 0..=chunk.len() {
                text.push(char::from(ALPHABET[((group >> (18 - 6 * index)) & 63) as usize]));
            }
        }
        text
    };
    let tampered = [
        "not-a-cursor".to_owned(),
        "!!!".to_owned(),
        "a".to_owned(),
        encode(json!("n")),
        encode(json!(["x", 1])),
        encode(json!(["n", {"nested": true}])),
        encode(json!(["n", "not a number"])),
        encode(json!(["n", 1, 2])),
        // A well-formed cursor for a row that does not exist.
        encode(json!(["n", 99_999])),
        encode(json!(["p", 99_999])),
    ];
    for cursor in tampered {
        let page = load(&table, &format!("sort=title&cursor={cursor}")).await?;
        assert_eq!(page.keys, expected_first, "cursor `{cursor}`");
    }

    // A cursor whose row was deleted since also starts over, instead of showing an empty or skewed page.
    let second = load(
        &table,
        &format!("sort=title&cursor={}", first.next.expect("a next page")),
    )
    .await?;
    let boundary = &expected_first[2];
    laravel::db::table("posts")
        .filter(laravel::db::col("id").eq(boundary.parse::<i64>()?))
        .delete()
        .await?;
    assert_ne!(second.keys, expected_first);
    let stale = load(
        &table,
        &format!("sort=title&cursor={}", second.previous.expect("a previous cursor")),
    )
    .await?;
    assert!(!stale.keys.is_empty());

    Ok(())
}

#[laravel::test]
async fn cursor_paging_combines_with_search_filters_and_the_default_sort(_app: Application) -> laravel::Result<()> {
    let fixtures = seed().await?;
    laravel::db::table("posts")
        .filter(laravel::db::col("id").is_in([fixtures[0].id, fixtures[1].id, fixtures[2].id, fixtures[5].id]))
        .update(laravel::db::values! { status: "published" })
        .await?;
    let table = Table::make()
        .cursor_paginate()
        .per_page(2)
        .column(TextColumn::make("title").sortable().searchable())
        .filter(SelectFilter::make("status").options([("draft", "Draft"), ("published", "Published")]))
        .default_sort("title", laravel::db::Direction::Desc);
    let ids = |keep: fn(&Fixture) -> bool| -> Vec<String> {
        let mut kept: Vec<&Fixture> = fixtures.iter().filter(|fixture| keep(fixture)).collect();
        kept.sort_by(|a, b| b.title.cmp(a.title).then(a.id.cmp(&b.id)));
        kept.iter().map(|fixture| fixture.id.to_string()).collect()
    };

    // The default sort applies without a sort parameter: titles descending, then key.
    let walked: Vec<String> = forward(&table, "").await?.into_iter().flatten().collect();
    assert_eq!(walked, ids(|_| true));

    // A search narrows the rows that are paged; a filter narrows them further.
    let searched: Vec<String> = forward(&table, "search=b").await?.into_iter().flatten().collect();
    assert_eq!(searched, ids(|fixture| fixture.title == "b"));
    let both: Vec<String> = forward(&table, "search=b&filters[status]=published")
        .await?
        .into_iter()
        .flatten()
        .collect();
    let published_b: Vec<String> = ids(|fixture| fixture.title == "b")
        .into_iter()
        .filter(|id| {
            [fixtures[0].id, fixtures[2].id, fixtures[5].id]
                .iter()
                .any(|published| &published.to_string() == id)
        })
        .collect();
    assert_eq!(both, published_b);

    Ok(())
}

#[laravel::test]
async fn a_cursor_table_works_as_a_widget(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let widget = TableWidget::load::<Post>("Latest posts", table(), &request("latest_posts_sort=title")).await?;
    let json = serde_json::to_value(laravel_admin::Widget::from(widget))?;
    assert_eq!(json["props"]["table"]["rows"]["mode"], "cursor");
    assert!(
        json["props"]["table"]["rows"]["nextUrl"]
            .as_str()
            .is_some_and(|url| url.contains("latest_posts_cursor=")),
        "{json}"
    );

    Ok(())
}
