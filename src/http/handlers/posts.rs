use std::sync::Arc;

use laravel::db::Direction;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel_admin::{
    Action, BadgeColumn, BooleanColumn, Checkbox, DateColumn, DeleteAction, DeleteBulkAction, Form, OptionsPage,
    Select, SelectFilter, Stat, Table, TextColumn, TextInput, Textarea, Widget,
};
use serde_json::json;

use laravel::validation::Sometimes;

use crate::models::{Author, Post};

const STATUSES: [(&str, &str); 2] = [("draft", "Draft"), ("published", "Published")];

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    pub title: String,
    pub body: Option<String>,
    pub status: String,
    pub author_id: Option<i64>,
    pub featured: Sometimes<bool>,
}

fn form() -> Form {
    Form::make()
        .options_url("/posts/options")
        .field(TextInput::make("title").required().max_length(255))
        .field(Textarea::make("body"))
        .field(Select::make("status").required().options(STATUSES))
        .field(
            Select::make("author_id")
                .label("Author")
                .relationship::<Author>("name")
                .preload(),
        )
        .field(Checkbox::make("featured"))
}

fn table() -> Table {
    let publish = |name: &str| {
        Action::make(name)
            .icon("check")
            .color("green")
            .requires_confirmation()
            .success_message("Post published.")
            .visible(|post: &Post| post.status == "draft")
            .handle(|post: Post, _| post.publish())
    };

    Table::make()
        .column(TextColumn::make("title").sortable().searchable())
        .column(
            TextColumn::make("author_id")
                .label("Author")
                .relationship::<Author>("name"),
        )
        .column(BadgeColumn::make("status").colors([("draft", "gray"), ("published", "green")]))
        .column(BooleanColumn::make("featured"))
        .column(DateColumn::make("created_at").label("Created").sortable())
        .filter(SelectFilter::make("status").options(STATUSES))
        .filter(
            SelectFilter::make("author_id")
                .label("Author")
                .relationship::<Author>("name"),
        )
        .filter_options_url("/posts/filter-options")
        .default_sort("created_at", Direction::Desc)
        .per_page(10)
        .record_labels("post", "posts")
        .actions([publish("publish"), DeleteAction::make()])
        .bulk_actions([
            publish("publish_selected").label("Publish selected"),
            assign_author(),
            DeleteBulkAction::make(),
        ])
        .actions_url("/posts/actions")
}

/// A bulk action whose dialog has a relationship select, which searches `/posts/actions/assign_author/options/author_id`.
fn assign_author() -> Action {
    Action::make("assign_author")
        .icon("refresh")
        .modal_heading("Assign author")
        .confirm_label("Assign")
        .success_message("Author assigned.")
        .form(
            Form::make().field(
                Select::make("author_id")
                    .label("Author")
                    .required()
                    .relationship::<Author>("name"),
            ),
        )
        .handle(|mut post: Post, data| async move {
            let author_id = data["author_id"].as_i64();
            update!(post { author_id }).await?;
            Ok(())
        })
}

pub async fn index(request: Request) -> laravel::Result<Page> {
    let table = table().load::<Post>(&request).await?;

    let drafts = Post::query().filter(Post::status.eq("draft")).count().await?;
    let widgets: Vec<Widget> = vec![
        Stat::make("Posts", table.rows.total())
            .description(format!("{drafts} still drafts"))
            .column_span(4)
            .into(),
    ];

    Ok(inertia::render("posts/Index", props! { table, widgets }))
}

pub async fn create() -> laravel::Result<Page> {
    let form = form().resolve().await?;
    let action = json!({ "url": "/posts", "method": "post" });

    Ok(inertia::render(
        "posts/Create",
        props! { form, values => json!({}), action },
    ))
}

pub async fn store(request: Request) -> laravel::Result<Redirect> {
    form().validate(&request).await?;
    let input = request.validate::<StorePost>().await?;
    create!(Post { ..input }).await?;
    inertia::flash("toast", "Post created.")?;

    Ok(Redirect::to("/posts"))
}

pub async fn options(Params(field): Params<String>, request: Request) -> laravel::Result<Json<OptionsPage>> {
    form().options(&field, &Arc::new(request)).await
}

pub async fn filter_options(Params(filter): Params<String>, request: Request) -> laravel::Result<Json<OptionsPage>> {
    table().filter_options(&filter, &request).await
}

pub async fn action_options(
    Params((name, field)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Json<OptionsPage>> {
    table().action_options(&name, &field, &Arc::new(request)).await
}

pub async fn run_action(Params(name): Params<String>, request: Request) -> laravel::Result<Redirect> {
    table().run_action::<Post>(&name, &Arc::new(request)).await
}
