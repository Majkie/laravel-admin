use laravel_admin::{
    DeleteAction, DeleteBulkAction, EditAction, ExportAction, ExportBulkAction, ForceDeleteAction,
    ForceDeleteBulkAction, Form, ImportAction, ImportColumn, Relation, Resource, RestoreAction, RestoreBulkAction,
    Table, TextColumn, TextInput, TrashedFilter, ViewAction,
};

use super::PostResource;
use crate::models::{Author, Post};

pub struct AuthorResource;

#[laravel::input(fills = Author)]
#[validate(anyone)]
pub struct AuthorInput {
    pub name: String,
    pub email: String,
    pub team_id: Option<i64>,
}

impl Resource for AuthorResource {
    type Model = Author;
    type Input = AuthorInput;

    fn navigation_group() -> Option<String> {
        Some("People".into())
    }

    fn navigation_icon() -> Option<String> {
        Some("users".into())
    }

    fn has_view() -> bool {
        true
    }

    fn form(form: Form) -> Form {
        form.schema([
            TextInput::make("name").required().max_length(255),
            TextInput::make("email").required().email(),
        ])
    }

    fn table(table: Table) -> Table {
        table
            .columns([
                TextColumn::make("id").label("ID").sortable(),
                TextColumn::make("name").sortable().searchable(),
                TextColumn::make("email").sortable().searchable(),
                TextColumn::make("posts_count")
                    .label("Posts")
                    .counts::<Post>("author_id")
                    .sortable(),
                TextColumn::make("deleted_at")
                    .label("Deleted")
                    .exportable(false)
                    .toggleable()
                    .hidden_by_default(),
            ])
            .filter(TrashedFilter::make())
            .action(ViewAction::make())
            .action(DeleteAction::make())
            .action(EditAction::make())
            .action(RestoreAction::make())
            .action(ForceDeleteAction::make())
            .bulk_action(DeleteBulkAction::make())
            .bulk_action(RestoreBulkAction::make())
            .bulk_action(ForceDeleteBulkAction::make())
            .bulk_action(ExportBulkAction::make())
            .header_action(ExportAction::make())
            .header_action(
                ImportAction::make()
                    .columns([
                        ImportColumn::make("name").required().example("Ann Author"),
                        ImportColumn::make("email").required().example("ann@example.com"),
                    ])
                    .update_by("email"),
            )
    }

    fn relations() -> Vec<Relation> {
        vec![Relation::has_many::<PostResource>("author_id").nested()]
    }
}
