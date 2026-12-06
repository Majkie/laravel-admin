use laravel_admin::{Form, Resource, Step, Table, TextColumn, TextInput, Wizard};

use crate::models::Team;

/// The form of the panel's "New team" and "Team settings" pages, as a wizard. It is not listed in the navigation.
pub struct TeamResource;

#[laravel::input(fills = Team)]
#[validate(anyone)]
pub struct TeamInput {
    pub name: String,
    pub slug: String,
}

impl Resource for TeamResource {
    type Model = Team;
    type Input = TeamInput;

    fn form(form: Form) -> Form {
        form.field(Wizard::make([
            Step::make("Team")
                .description("What do you call it?")
                .icon("building")
                .field(TextInput::make("name").required().max_length(255)),
            Step::make("Address")
                .description("Where does it live?")
                .icon("globe")
                .field(
                    TextInput::make("slug")
                        .required()
                        .max_length(255)
                        .helper_text("Used in the panel's URLs."),
                ),
        ]))
    }

    fn table(table: Table) -> Table {
        table.column(TextColumn::make("name"))
    }
}
