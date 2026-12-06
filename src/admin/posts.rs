use laravel::db::{Builder, Direction, col};
use laravel::http::Request;
use laravel::model::update;
use laravel::time::civil;
use laravel::validation::Sometimes;
use laravel_admin::{
    Action, BadgeColumn, BadgesColumn, BooleanEntry, CollectionPage, Component, DateColumn, DatePicker,
    DateRangeFilter, DeleteAction, DeleteBulkAction, EditAction, EditorTool, FileUpload, Form, FullTextSearch,
    ImageColumn, ImageEntry, ImageUpload, Infolist, MarkdownEditor, MultiSelect, Notification, NotificationAction,
    QueryBuilder, RecordPage, Resource, RichEditor, Section, Select, SelectFilter, Summarize, Table, TagsInput,
    TextColumn, TextEntry, TextInput, Textarea, Toggle, ToggleColumn, ViewAction, Widgets, field, tenancy,
};
use serde_json::json;

use super::AuthorResource;
use crate::models::{Author, City, Country, Post, PostPolicy, User};

pub struct PostResource;

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct PostInput {
    pub title: String,
    pub body: Option<String>,
    pub status: String,
    pub author_id: Option<i64>,
    /// Set by the panel, never taken from the form: the tenant column is hidden and overwritten.
    pub team_id: Option<i64>,
    pub slug: Option<String>,
    pub country_id: Option<i64>,
    pub city_id: Option<i64>,
    pub feature_reason: Option<String>,
    pub featured: Sometimes<bool>,
    pub published_at: Option<civil::Date>,
    pub keywords: Option<serde_json::Value>,
    pub cover: Option<String>,
    pub attachments: Option<serde_json::Value>,
    pub summary: Option<String>,
    pub notes: Option<String>,
}

const STATUSES: [(&str, &str); 2] = [("draft", "Draft"), ("published", "Published")];

impl Resource for PostResource {
    type Model = Post;
    type Input = PostInput;

    fn navigation_group() -> Option<String> {
        Some("Content".into())
    }

    fn navigation_icon() -> Option<String> {
        Some("file".into())
    }

    /// One query per full page load; the count of posts waiting to be published.
    async fn navigation_badge(_request: &Request) -> laravel::Result<Option<String>> {
        let drafts = tenancy::query::<Post>()
            .filter(Post::status.eq("draft"))
            .count()
            .await?;
        Ok((drafts > 0).then(|| drafts.to_string()))
    }

    fn has_view() -> bool {
        true
    }

    fn view_query(query: Builder<Post>) -> Builder<Post> {
        query.with((Post::author, Post::tags))
    }

    fn infolist(infolist: Infolist) -> Infolist {
        infolist.columns(3).schema([
            Component::from(
                Section::make("Content")
                    .column_span(2)
                    .columns(2)
                    .field(TextEntry::make("title").bold().copyable().column_span_full())
                    .field(TextEntry::make("slug").prefix("/posts/").copyable())
                    .field(TextEntry::make("author.name").label("Author").placeholder("No author"))
                    .field(TextEntry::make("keywords").badge().column_span_full())
                    .field(TextEntry::make("summary").html().column_span_full())
                    .field(TextEntry::make("notes").markdown().column_span_full()),
            ),
            Component::from(
                Section::make("Publishing")
                    .column_span(1)
                    .field(
                        TextEntry::make("status")
                            .options(STATUSES)
                            .colors([("draft", "gray"), ("published", "green")]),
                    )
                    .field(BooleanEntry::make("featured").labels("In the spotlight", "Not featured"))
                    .field(TextEntry::make("published_at").label("Publish on").date())
                    .field(TextEntry::make("created_at").label("Created").since())
                    .field(TextEntry::make("tags.name").label("Tags").badge()),
            ),
            Component::from(
                Section::make("Media")
                    .column_span_full()
                    .field(ImageEntry::make("cover").disk("public").size(160)),
            ),
        ])
    }

    fn collection_pages() -> Vec<CollectionPage<Self>> {
        vec![
            CollectionPage::make("import", "admin/posts/Import")
                .label("Import")
                .props(|_| async { Ok(json!({ "statuses": STATUSES }).as_object().cloned().unwrap_or_default()) }),
        ]
    }

    fn record_pages() -> Vec<RecordPage<Self>> {
        vec![
            RecordPage::make("analytics", "admin/posts/Analytics")
                .label("Analytics")
                .icon("chart")
                .props(|_, post: Post| async move {
                    let words = post.body.as_deref().map_or(0, |body| body.split_whitespace().count());
                    Ok(json!({
                        "words": words,
                        "readingMinutes": words.div_ceil(200).max(1),
                        "status": post.status,
                        "featured": post.featured,
                    })
                    .as_object()
                    .cloned()
                    .unwrap_or_default())
                }),
        ]
    }

    async fn can_delete(request: &Request, post: &Post) -> laravel::Result<bool> {
        request.can(PostPolicy::delete, post).await
    }

    fn widgets() -> Option<Widgets> {
        Some(super::post_widgets())
    }

    fn form(form: Form) -> Form {
        form.columns(3)
            .field(
                Section::make("Content")
                    .description("What readers see.")
                    .column_span(2)
                    .field(
                        TextInput::make("title")
                            .required()
                            .max_length(255)
                            .character_count()
                            .placeholder("A great title")
                            .column_span_full()
                            // The slug follows the title until the user writes their own.
                            .after_state_updated(|state| async move {
                                let previous = state.old::<String>("title").unwrap_or_default();
                                if state.string("slug") == slugify(&previous) {
                                    state.set("slug", slugify(&state.string("title")));
                                }
                                Ok(())
                            }),
                    )
                    // Checked against the posts table when the user leaves the field, skipping the post being edited.
                    .field(
                        TextInput::make("slug")
                            .max_length(255)
                            .helper_text("Used in the post's URL. Checked for uniqueness when you leave the field.")
                            .unique(Post::slug)
                            .column_span_full(),
                    )
                    .field(Textarea::make("body").rows(6).column_span_full())
                    .field(TagsInput::make("keywords").max_tags(8).column_span_full()),
            )
            .field(
                Section::make("Publishing")
                    .column_span(1)
                    .field(Select::make("status").required().options(STATUSES))
                    .field(
                        DatePicker::make("published_at")
                            .label("Publish on")
                            .helper_text("Leave empty to publish without a date."),
                    )
                    .field(Toggle::make("featured").on_label("In the spotlight"))
                    // Shown, and required, only for featured posts: the browser and the server evaluate the same condition.
                    .field(
                        Textarea::make("feature_reason")
                            .rows(3)
                            .placeholder("Why does this post deserve the spotlight?")
                            .visible_when(field("featured").is_true())
                            .required_when(field("featured").is_true()),
                    ),
            )
            .field(
                Section::make("Relations")
                    .columns(2)
                    .collapsible()
                    .column_span_full()
                    .field(
                        Select::make("author_id")
                            .label("Author")
                            .relationship::<Author>("name")
                            .create_option_resource::<AuthorResource>(),
                    )
                    .field(MultiSelect::make("tags").relationship(Post::tags, "name"))
                    .field(
                        Select::make("country_id")
                            .label("Country")
                            .relationship::<Country>("name"),
                    )
                    // The cities of the chosen country: the search request carries `country_id`, and a city of another
                    // country is cleared and refused.
                    .field(
                        Select::make("city_id")
                            .label("City")
                            .relationship::<City>("name")
                            .depends_on("country_id", |cities, state| async move {
                                Ok(match state.get::<i64>("country_id") {
                                    Some(country) => cities.filter(col("country_id").eq(country)),
                                    None => cities.filter(col("id").eq(0)),
                                })
                            }),
                    ),
            )
            .field(
                Section::make("Media")
                    .description("Files upload as soon as they are dropped and are saved with the post.")
                    .column_span_full()
                    .field(
                        ImageUpload::make("cover")
                            .max_size(2048)
                            .directory("posts/covers")
                            .helper_text("PNG, JPEG, GIF or WebP up to 2 MB.")
                            .column_span_full(),
                    )
                    .field(
                        FileUpload::make("attachments")
                            .multiple()
                            .reorderable()
                            .max_files(4)
                            .max_size(5 * 1024)
                            .accepted_types(["application/pdf", ".csv", "image/*"])
                            .directory("posts/attachments")
                            .helper_text("Up to 4 files of 5 MB: PDF, CSV or images. Drag to reorder.")
                            .column_span_full(),
                    )
                    .field(
                        RichEditor::make("summary")
                            .toolbar([
                                EditorTool::Bold,
                                EditorTool::Italic,
                                EditorTool::Underline,
                                EditorTool::Link,
                                EditorTool::BulletList,
                                EditorTool::OrderedList,
                                EditorTool::Blockquote,
                                EditorTool::Undo,
                                EditorTool::Redo,
                            ])
                            .helper_text("Saved as sanitised HTML.")
                            .column_span_full(),
                    )
                    .field(
                        MarkdownEditor::make("notes")
                            .label("Editor notes")
                            .helper_text("Markdown, with a preview tab.")
                            .column_span_full(),
                    ),
            )
    }

    fn table(table: Table) -> Table {
        table
            .column(TextColumn::make("id").label("ID").sortable())
            .column(
                TextColumn::make("title")
                    .sortable()
                    .searchable()
                    .limit(40)
                    .description_using(|post: &Post| post.slug.clone()),
            )
            .column(
                TextColumn::make("author_id")
                    .label("Author")
                    .relationship::<Author>("name")
                    .sortable()
                    .searchable(),
            )
            .column(BadgeColumn::make("status").colors([("draft", "gray"), ("published", "green")]))
            // Only published posts can go into the spotlight from the table; the form has no such rule.
            .column(
                ToggleColumn::make("featured")
                    .label("Featured")
                    .disabled_when(|post: &Post| post.status != "published"),
            )
            .column(
                DateColumn::make("published_at")
                    .label("Publish on")
                    .date()
                    .sortable()
                    .toggleable(),
            )
            .column(BadgesColumn::make("tags").many_to_many(Post::tags, "name"))
            .column(
                DateColumn::make("created_at")
                    .label("Created")
                    .since()
                    .sortable()
                    .toggleable(),
            )
            .column(
                DateColumn::make("updated_at")
                    .label("Updated")
                    .date_time()
                    .toggleable()
                    .hidden_by_default(),
            )
            .column(ImageColumn::make("cover").disk("public").size(40))
            .column(
                TextColumn::make("sort_order")
                    .label("Position")
                    .sortable()
                    .toggleable()
                    .summarize(Summarize::Max),
            )
            .filter(SelectFilter::make("status").options(STATUSES))
            .filter(
                SelectFilter::make("author_id")
                    .label("Author")
                    .relationship::<Author>("name"),
            )
            .filter(SelectFilter::make("tags").label("Tag").many_to_many(Post::tags, "name"))
            .filter(DateRangeFilter::make("created_at").label("Created"))
            .filter(
                QueryBuilder::make("query")
                    .label("Advanced")
                    .text("title")
                    .number("id")
                    .date("published_at")
                    .labeled("Publish on")
                    .boolean("featured")
                    .select("status", STATUSES)
                    .many_to_many("tags", Post::tags),
            )
            .view("Published", |q| q.filter(col("status").eq("published")))
            .view("Drafts", |q| q.filter(col("status").eq("draft")))
            .view("Featured", |q| q.filter(col("featured").eq(true)))
            .groupable(["status", "author_id"])
            .reorderable("sort_order")
            // SQLite searches the FTS5 table the posts migration keeps in sync; PostgreSQL and MySQL use the
            // full-text index on the same columns. The author column still searches the author's name.
            .full_text_search(FullTextSearch::columns(["title", "body"]).fts5("posts_fts"))
            .default_sort("created_at", Direction::Desc)
            .actions([
                ViewAction::make(),
                EditAction::make(),
                publish(),
                change_status(),
                change_location(),
                DeleteAction::make(),
            ])
            .bulk_actions([publish_selected(), assign_author(), DeleteBulkAction::make()])
            .header_actions([publish_all_drafts()])
    }
}

/// `Hello, World!` becomes `hello-world`.
fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for word in text
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        if !slug.is_empty() {
            slug.push('-');
        }
        slug.push_str(&word.to_lowercase());
    }
    slug
}

fn only_drafts(post: &Post) -> bool {
    post.status == "draft"
}

fn publish() -> Action {
    Action::make("publish")
        .icon("check")
        .color("green")
        .requires_confirmation()
        .modal_description("The post goes live right away.")
        .visible(only_drafts)
        .handle_with(|post: Post, _, cx| async move {
            let view = NotificationAction::make("View post").url(format!("/admin/posts/{}", post.id));
            let title = match cx.user().await? {
                Some(user) => format!("{} (published by {})", post.title, user.name),
                None => post.title.clone(),
            };
            post.publish().await?;

            // The signed-in user sees a rich toast; every user finds the news in the bell.
            let published = Notification::make()
                .title("Post published")
                .body(title)
                .success()
                .action(view);
            let users = User::all().await?;
            published.clone().send_to_many(&users).await?;
            published.send()
        })
}

fn publish_selected() -> Action {
    Action::make("publish_selected")
        .label("Publish selected")
        .icon("check")
        .color("green")
        .requires_confirmation()
        .modal_heading("Publish selected posts?")
        .modal_description("Posts that are already published are skipped.")
        .success_message("Posts published.")
        .visible(only_drafts)
        .handle(|post: Post, _| post.publish())
}

fn publish_all_drafts() -> Action {
    Action::make("publish_all_drafts")
        .label("Publish all drafts")
        .icon("send")
        .requires_confirmation()
        .modal_description("Every draft goes live right away.")
        .success_message("Drafts published.")
        .handle_header(|_| async {
            // Not `Post::query()`: that would publish the drafts of every team.
            tenancy::query::<Post>()
                .filter(Post::status.eq("draft"))
                .update()
                .status("published")
                .await?;
            Ok(())
        })
}

/// A bulk action whose dialog searches its author select at `{panel}/posts/actions/assign_author/options/author_id`.
fn assign_author() -> Action {
    Action::make("assign_author")
        .label("Assign author")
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

fn change_status() -> Action {
    Action::make("change_status")
        .icon("refresh")
        .modal_heading("Change status")
        .confirm_label("Save status")
        .success_message("Status changed.")
        .form(Form::make().field(Select::make("status").required().options(STATUSES)))
        .handle(|mut post: Post, data| async move {
            let status = data["status"].as_str().unwrap_or_default().to_owned();
            update!(post { status }).await?;
            Ok(())
        })
}

/// A row action whose dialog opens with the post's own country and city, labelled without searching, and
/// whose city select follows the country: the dialog's live requests go to `.../actions/change_location/form-state`.
fn change_location() -> Action {
    Action::make("change_location")
        .icon("refresh")
        .modal_heading("Change location")
        .confirm_label("Save location")
        .success_message("Location changed.")
        .form(
            Form::make()
                .field(
                    Select::make("country_id")
                        .label("Country")
                        .required()
                        .relationship::<Country>("name"),
                )
                .field(
                    Select::make("city_id")
                        .label("City")
                        .required()
                        .relationship::<City>("name")
                        .depends_on("country_id", |cities, state| async move {
                            Ok(match state.get::<i64>("country_id") {
                                Some(country) => cities.filter(col("country_id").eq(country)),
                                None => cities.filter(col("id").eq(0)),
                            })
                        }),
                ),
        )
        .handle(|mut post: Post, data| async move {
            let (country_id, city_id) = (data["country_id"].as_i64(), data["city_id"].as_i64());
            update!(post { country_id, city_id }).await?;
            Ok(())
        })
}
