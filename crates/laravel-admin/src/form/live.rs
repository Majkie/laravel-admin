use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use laravel::http::Request;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Field;
use crate::form::choice::{Choice, text};
use crate::form::field::selected;
use crate::form::state::FormState;

/// What [`Form::validate_state`] accepted.
#[derive(Debug, Clone)]
pub struct Validated {
    /// The values of the fields that took part, by name.
    pub values: Map<String, Value>,
    /// The fields that were hidden or disabled, whose submitted values were ignored.
    pub ignored: Vec<String>,
}

/// The body of a request to a form's [`state_url`](Form::state_url).
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct LiveRequest {
    /// The current values of all the form's fields.
    pub state: Map<String, Value>,
    /// What the changed fields held before they changed.
    pub previous: Map<String, Value>,
    /// The fields changed since the last answer.
    pub changed: Vec<String>,
    /// The fields to validate and report errors for.
    pub validate: Vec<String>,
}

impl LiveRequest {
    /// Reads the JSON body of `request`.
    pub fn from_request(request: &Request) -> laravel::Result<Self> {
        let body: Map<String, Value> = request.parse()?;
        serde_json::from_value(Value::Object(body)).map_err(|_| laravel::abort(422))
    }

    /// The [`FormState`] the request describes.
    #[must_use]
    pub fn state(&self, request: Arc<Request>) -> FormState {
        FormState::new(request, self.state.clone()).with_changes(self.previous.clone(), self.changed.clone())
    }
}

/// What the server changed about a field while reacting: serialized into [`LiveResponse::fields`].
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldPatch {
    /// The field's new options.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<Choice>>,
    /// Whether the server hides the field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    /// Whether the server disables the field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    /// The new text of a [`Placeholder`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

impl FieldPatch {
    pub(super) fn apply(self, field: &mut Field) {
        if let Some(content) = self.content {
            field.props.insert("content".into(), content.into());
        }
        if let Some(options) = self.options {
            field
                .props
                .insert("options".into(), serde_json::to_value(options).unwrap_or_default());
        }
        field.hidden |= self.hidden.unwrap_or(false);
        field.disabled |= self.disabled.unwrap_or(false);
    }
}

/// The answer to a [`LiveRequest`], serialized as `{ state, fields, errors, validated }`.
#[derive(Debug, Serialize)]
pub struct LiveResponse {
    /// The values the closures set, by field name.
    pub state: Map<String, Value>,
    /// The options and visibility of the fields that react to the change, by field name.
    pub fields: BTreeMap<String, FieldPatch>,
    /// The first error of each validated field that failed, by field name.
    pub errors: BTreeMap<String, String>,
    /// The fields that were validated, so the browser clears the errors of those that passed.
    pub validated: Vec<String>,
}

/// Empties `field` when its value is not among the `choices` it now offers.
pub(super) fn drop_unoffered(state: &FormState, field: &Field, choices: &[Choice]) {
    let offered: HashSet<String> = choices.iter().map(|choice| text(&choice.value)).collect();
    let current = selected(state.value(&field.name).as_ref());
    let kept: Vec<Value> = current
        .iter()
        .filter(|value| offered.contains(&text(value)))
        .cloned()
        .collect();
    if kept.len() == current.len() {
        return;
    }
    if field.multiple() {
        state.set(&field.name, kept);
    } else {
        state.clear(&field.name);
    }
}
