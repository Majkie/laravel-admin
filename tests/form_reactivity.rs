//! Reactive forms: conditions, live requests, dependent selects and live validation on the Post resource.

use app::models::{City, Country, Post};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn location() -> laravel::Result<(Country, City, Country, City)> {
    let nl = create!(Country { name: "Netherlands" }).await?;
    let ams = create!(City {
        name: "Amsterdam",
        country_id: nl.id
    })
    .await?;
    let be = create!(Country { name: "Belgium" }).await?;
    let bru = create!(City {
        name: "Brussels",
        country_id: be.id
    })
    .await?;
    Ok((nl, ams, be, bru))
}

async fn ask(app: &Application, url: &str, body: Value) -> Value {
    app.post(url)
        .header("Accept", "application/json")
        .json(body)
        .await
        .json()
}

#[laravel::test]
async fn forms_know_where_to_ask_for_live_updates(app: Application) -> laravel::Result<()> {
    let post = create!(Post { title: "Hello" }).await?;

    app.get("/admin/posts/create")
        .await
        .assert_inertia()
        .equals("form.stateUrl", "/admin/posts/form-state")
        .equals("form.fields.1.name", "slug")
        .equals("form.fields.1.live", json!({ "on": "blur", "validate": true }));

    // The edit form is a lazy prop: `the_edit_form_ships_its_state_url_and_conditions` loads it.
    app.get(format!("/admin/posts/{}/edit", post.id)).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn the_edit_form_ships_its_state_url_and_conditions(app: Application) -> laravel::Result<()> {
    let post = create!(Post { title: "Hello" }).await?;
    let url = format!("/admin/posts/{}/edit", post.id);
    let response = app
        .get(&url)
        .header("X-Inertia-Partial-Component", "admin/resources/Edit")
        .header("X-Inertia-Partial-Data", "form")
        .await;
    response
        .assert_inertia()
        .equals("form.stateUrl", format!("/admin/posts/{}/form-state", post.id))
        .scope("form.fields.7", |field| {
            field
                .equals("name", "feature_reason")
                .equals("visibleWhen", json!({ "op": "eq", "field": "featured", "value": true }))
                .equals(
                    "requiredWhen",
                    json!({ "op": "eq", "field": "featured", "value": true }),
                )
                .equals("required", false)
                .etc()
        });
    Ok(())
}

#[laravel::test]
async fn the_slug_follows_the_title_until_the_user_writes_their_own(app: Application) {
    let answer = ask(
        &app,
        "/admin/posts/form-state",
        json!({
            "state": { "title": "Hello World", "slug": "hello" },
            "previous": { "title": "Hello" },
            "changed": ["title"],
        }),
    )
    .await;
    assert_eq!(answer["state"], json!({ "slug": "hello-world" }));

    let answer = ask(
        &app,
        "/admin/posts/form-state",
        json!({
            "state": { "title": "Hello World", "slug": "my-own" },
            "previous": { "title": "Hello" },
            "changed": ["title"],
        }),
    )
    .await;
    assert_eq!(answer["state"], json!({}));
}

#[laravel::test]
async fn a_taken_slug_is_reported_on_blur_and_the_posts_own_slug_is_not(app: Application) -> laravel::Result<()> {
    let mine = create!(Post {
        title: "Mine",
        slug: "taken"
    })
    .await?;
    let other = create!(Post {
        title: "Other",
        slug: "other"
    })
    .await?;

    // Creating: the slug is taken.
    let answer = ask(
        &app,
        "/admin/posts/form-state",
        json!({ "state": { "slug": "taken" }, "changed": ["slug"], "validate": ["slug"] }),
    )
    .await;
    assert_eq!(answer["errors"], json!({ "slug": "The Slug has already been taken." }));
    assert_eq!(answer["validated"], json!(["slug"]));

    // Only the touched fields are validated: the missing title is not reported.
    assert!(answer["errors"].get("title").is_none());

    // Editing: the post's own slug is fine, another post's is not.
    let edit = format!("/admin/posts/{}/form-state", mine.id);
    let answer = ask(
        &app,
        &edit,
        json!({ "state": { "slug": "taken" }, "validate": ["slug"] }),
    )
    .await;
    assert_eq!(answer["errors"], json!({}));
    let answer = ask(
        &app,
        &edit,
        json!({ "state": { "slug": "other" }, "validate": ["slug"] }),
    )
    .await;
    assert_eq!(answer["errors"], json!({ "slug": "The Slug has already been taken." }));

    // Saving enforces the same rule.
    app.put(format!("/admin/posts/{}", other.id))
        .header("Accept", "application/json")
        .json(json!({ "title": "Other", "status": "draft", "slug": "taken" }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[("slug", "The Slug has already been taken.")]);
    app.put(format!("/admin/posts/{}", mine.id))
        .header("Accept", "application/json")
        .json(json!({ "title": "Mine", "status": "draft", "slug": "taken" }))
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn an_unknown_record_or_a_malformed_body_is_refused(app: Application) {
    app.post("/admin/posts/999/form-state")
        .header("Accept", "application/json")
        .json(json!({ "state": {} }))
        .await
        .assert_status(404);
    app.post("/admin/posts/form-state")
        .header("Accept", "application/json")
        .json(json!({ "state": "nope" }))
        .await
        .assert_status(422);
}

#[laravel::test]
async fn cities_follow_the_country_in_search_live_updates_and_saving(app: Application) -> laravel::Result<()> {
    let (nl, ams, be, bru) = location().await?;

    // The options search is scoped by the state the browser sends: just the fields the scope depends on.
    let state = serde_json::to_string(&json!({ "country_id": nl.id })).unwrap();
    let found = app
        .get(format!(
            "/admin/posts/options/city_id?{}",
            form_urlencoded(&[("state", &state)])
        ))
        .await
        .json();
    assert_eq!(found["options"], json!([{ "value": ams.id, "label": "Amsterdam" }]));
    // Without a country nothing is offered.
    let found = app.get("/admin/posts/options/city_id").await.json();
    assert_eq!(found["options"], json!([]));

    // The selected value is labelled with an `ids` lookup, whatever the scope.
    let found = app
        .get(format!(
            "/admin/posts/options/city_id?ids={}&ids={}&ids=999",
            bru.id, ams.id
        ))
        .await
        .json();
    assert_eq!(found["options"].as_array().unwrap().len(), 2);
    assert_eq!(found["hasMore"], false);

    // Changing the country clears a city that does not belong to it, and refreshes the city's options.
    let answer = ask(
        &app,
        "/admin/posts/form-state",
        json!({
            "state": { "country_id": be.id, "city_id": ams.id },
            "previous": { "country_id": nl.id },
            "changed": ["country_id"],
        }),
    )
    .await;
    assert_eq!(answer["state"], json!({ "city_id": null }));
    assert_eq!(answer["fields"]["city_id"]["options"], json!([]));

    let answer = ask(
        &app,
        "/admin/posts/form-state",
        json!({
            "state": { "country_id": nl.id, "city_id": ams.id },
            "changed": ["country_id"],
        }),
    )
    .await;
    assert_eq!(answer["state"], json!({}));
    assert_eq!(
        answer["fields"]["city_id"]["options"],
        json!([{ "value": ams.id, "label": "Amsterdam" }])
    );

    // Saving refuses a city outside the country.
    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Trip", "status": "draft", "country_id": be.id, "city_id": ams.id }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[("city_id", "The selected City is invalid.")]);
    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Trip", "status": "draft", "country_id": nl.id, "city_id": ams.id }))
        .await
        .assert_redirect();
    Ok(())
}

fn form_urlencoded(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| {
            format!(
                "{key}={}",
                value.replace('{', "%7B").replace('}', "%7D").replace('"', "%22")
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

#[laravel::test]
async fn a_hidden_field_is_ignored_and_the_record_keeps_its_stored_value(app: Application) -> laravel::Result<()> {
    // Featured is required with a reason.
    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Spotlight", "status": "draft", "featured": true }))
        .await
        .assert_status(422)
        .assert_invalid_messages(&[("feature_reason", "The Feature reason field is required.")]);

    // Not featured: the reason is hidden, so a submitted one is ignored.
    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Quiet", "status": "draft", "feature_reason": "sneaky" }))
        .await
        .assert_redirect();
    let quiet = Post::query().filter(Post::title.eq("Quiet")).first().await?.unwrap();
    assert_eq!(quiet.feature_reason, None);

    app.post("/admin/posts")
        .header("Accept", "application/json")
        .json(json!({ "title": "Spot", "status": "draft", "featured": true, "feature_reason": "Great" }))
        .await
        .assert_redirect();
    let spot = Post::query().filter(Post::title.eq("Spot")).first().await?.unwrap();
    assert_eq!(spot.feature_reason.as_deref(), Some("Great"));

    // Unfeaturing hides the reason: whatever the form sends, the stored one stays.
    app.put(format!("/admin/posts/{}", spot.id))
        .header("Accept", "application/json")
        .json(json!({ "title": "Spot", "status": "draft", "featured": false, "feature_reason": "changed" }))
        .await
        .assert_redirect();
    let spot = Post::find_or_fail(spot.id).await?;
    assert_eq!(spot.feature_reason.as_deref(), Some("Great"));
    assert!(!spot.featured);
    Ok(())
}

#[laravel::test]
async fn nested_resource_forms_react_too(app: Application) -> laravel::Result<()> {
    let ann = create!(app::models::Author {
        name: "Ann",
        email: "ann@example.com"
    })
    .await?;
    create!(Post {
        title: "Taken",
        slug: "taken"
    })
    .await?;

    let base = format!("/admin/authors/{}/posts", ann.id);
    app.get(format!("{base}/create"))
        .await
        .assert_inertia()
        .equals("form.stateUrl", format!("{base}/form-state"));
    let answer = ask(
        &app,
        &format!("{base}/form-state"),
        json!({ "state": { "title": "New", "slug": "" }, "previous": { "title": "" }, "changed": ["title"], "validate": ["slug"] }),
    )
    .await;
    assert_eq!(answer["state"], json!({ "slug": "new" }));
    // The live request validates the values it is sent, which the title's change has not yet updated.
    assert_eq!(answer["errors"], json!({}));
    Ok(())
}

#[laravel::test]
async fn action_dialogs_react_and_label_a_prefilled_value_by_id(app: Application) -> laravel::Result<()> {
    let (nl, ams, be, bru) = location().await?;
    let post = create!(Post {
        title: "Move me",
        country_id: nl.id,
        city_id: ams.id
    })
    .await?;

    // The dialog opens with the row's own values, and its selects search at the action's endpoints.
    let response = app.get("/admin/posts").await;
    let actions = response
        .assert_inertia()
        .prop("table.rows.data.0.actions")
        .cloned()
        .unwrap_or_default();
    let dialog = actions
        .as_array()
        .and_then(|actions| actions.iter().find(|action| action["name"] == "change_location"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(dialog["values"], json!({ "country_id": nl.id, "city_id": ams.id }));

    // A prefilled searchable select labels its value with one lookup by id.
    let found = app
        .get(format!(
            "/admin/posts/actions/change_location/options/country_id?ids={}",
            nl.id
        ))
        .await
        .json();
    assert_eq!(found["options"], json!([{ "value": nl.id, "label": "Netherlands" }]));
    // Unknown ids and fields that are not relationships find nothing.
    app.get("/admin/posts/actions/change_location/options/city_id?ids=999")
        .await
        .assert_ok();
    app.get("/admin/posts/actions/change_location/options/nope?ids=1")
        .await
        .assert_status(404);

    // The dialog's live requests: the city follows the country.
    let answer = ask(
        &app,
        "/admin/posts/actions/change_location/form-state",
        json!({
            "state": { "country_id": be.id, "city_id": ams.id },
            "previous": { "country_id": nl.id },
            "changed": ["country_id"],
        }),
    )
    .await;
    assert_eq!(answer["state"], json!({ "city_id": null }));
    let _ = bru;

    app.post("/admin/posts/actions/nope/form-state")
        .header("Accept", "application/json")
        .json(json!({ "state": {} }))
        .await
        .assert_status(404);
    app.post("/admin/posts/actions/publish/form-state")
        .header("Accept", "application/json")
        .json(json!({ "state": {} }))
        .await
        .assert_status(404);

    // The action itself still runs.
    app.post("/admin/posts/actions/change_location")
        .json(json!({ "keys": [post.id], "data": { "country_id": be.id, "city_id": bru.id } }))
        .await
        .assert_redirect();
    assert_eq!(Post::find_or_fail(post.id).await?.city_id, Some(bru.id));
    Ok(())
}
