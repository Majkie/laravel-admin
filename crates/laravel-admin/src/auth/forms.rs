use laravel::validation::Rule;
use serde_json::Value;

use crate::form::{Checkbox, Field, Form, Hidden, TextInput};

pub(super) fn login() -> Form {
    Form::make()
        .field(email("email").prop("autocomplete", "username").prop("autofocus", true))
        .field(secret("password", "Password", "current-password"))
        .field(Checkbox::make("remember").label("Remember me"))
}

pub(super) fn forgot_password() -> Form {
    Form::make().field(email("email").prop("autocomplete", "email").prop("autofocus", true))
}

pub(super) fn reset_password(token: &str, email_address: &str) -> Form {
    Form::make()
        .field(Hidden::make("token").default(token))
        .field(
            email("email")
                .default(email_address)
                .prop("autocomplete", "username")
                .prop("readOnly", true),
        )
        .field(new_password("password", "New password").prop("autofocus", true))
        .field(confirmation())
}

pub(super) fn registration() -> Form {
    Form::make()
        .field(name().prop("autofocus", true))
        .field(email("email").prop("autocomplete", "email"))
        .field(new_password("password", "Password"))
        .field(confirmation())
}

pub(super) fn profile() -> Form {
    Form::make()
        .field(name())
        .field(email("email").prop("autocomplete", "email"))
}

pub(super) fn password() -> Form {
    Form::make()
        .field(secret("current_password", "Current password", "current-password"))
        .field(new_password("password", "New password"))
        .field(confirmation())
}

pub(super) fn value<'a>(values: &'a serde_json::Map<String, Value>, name: &str) -> &'a str {
    values.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn name() -> Field {
    Field::from(TextInput::make("name").label("Name").required().max_length(255)).prop("autocomplete", "name")
}

fn email(name: &str) -> Field {
    Field::from(
        TextInput::make(name)
            .label("Email address")
            .required()
            .email()
            .max_length(255),
    )
}

fn secret(name: &str, label: &str, autocomplete: &str) -> Field {
    Field::from(TextInput::make(name).label(label).required().password()).prop("autocomplete", autocomplete)
}

fn new_password(name: &str, label: &str) -> Field {
    Field::from(TextInput::make(name).label(label).required().password())
        .rule(Rule::password())
        .prop("autocomplete", "new-password")
}

fn confirmation() -> Field {
    Field::from(
        TextInput::make("password_confirmation")
            .label("Confirm password")
            .required()
            .password(),
    )
    .rule(Rule::same("password"))
    .prop("autocomplete", "new-password")
}
