//! [`FormState`]: the values of a form while Rust code reacts to them.
//!
//! Server-driven closures, such as [`after_state_updated`](crate::Select::after_state_updated),
//! [`options_using`](crate::Select::options_using), and the scopes of dependent relationship selects, receive
//! a `FormState`. It is a cheap handle (clone it freely into `async move` blocks) with typed reads and
//! writes, so closures never fight the borrow checker over a `&mut` argument:
//!
//! ```ignore
//! TextInput::make("title").after_state_updated(|state| async move {
//!     // Keep the slug in step with the title, unless the user wrote their own.
//!     if state.string("slug") == slugify(&state.old::<String>("title").unwrap_or_default()) {
//!         state.set("slug", slugify(&state.string("title")));
//!     }
//!     Ok(())
//! })
//! ```

use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use laravel::http::Request;
use laravel::model::Model;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::form::choice::record;

/// The record being edited, typed for the closures that ask for it and serialized for the rules.
#[derive(Clone)]
pub(crate) struct Record {
    model: Arc<dyn Any + Send + Sync>,
    values: Arc<Map<String, Value>>,
    key: Value,
}

impl Record {
    pub fn of<M: Model + Serialize>(model: M) -> Self {
        let values = record(&model);
        let key = values.get(M::META.key.name()).cloned().unwrap_or(Value::Null);
        Self {
            model: Arc::new(model),
            values: Arc::new(values),
            key,
        }
    }

    pub fn values(&self) -> &Map<String, Value> {
        &self.values
    }
}

struct Inner {
    request: Arc<Request>,
    values: Mutex<Map<String, Value>>,
    patches: Mutex<Map<String, Value>>,
    previous: Map<String, Value>,
    changed: Vec<String>,
    record: Option<Record>,
}

/// The current values of a form, and what changed since the client last asked.
///
/// Reads are lenient about JSON types, as form input is: a text input holding `"5"` reads as `5_i64`.
/// Writes with [`set`](Self::set) are sent back to the browser, which applies them to every field the
/// user has not edited since asking.
#[derive(Clone)]
pub struct FormState(Arc<Inner>);

impl std::fmt::Debug for FormState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormState")
            .field("changed", &self.0.changed)
            .finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FormState {
    /// The state of a form holding `values`, answering `request`.
    #[must_use]
    pub fn new(request: Arc<Request>, values: Map<String, Value>) -> Self {
        Self(Arc::new(Inner {
            request,
            values: Mutex::new(values),
            patches: Mutex::new(Map::new()),
            previous: Map::new(),
            changed: Vec::new(),
            record: None,
        }))
    }

    fn inner(&mut self) -> &mut Inner {
        Arc::get_mut(&mut self.0).expect("a form state is configured before it is shared")
    }

    /// The record the form edits, readable with [`record`](Self::record).
    ///
    /// # Panics
    ///
    /// Panics when the state has already been cloned.
    #[must_use]
    pub fn with_record<M: Model + Serialize>(mut self, model: M) -> Self {
        self.inner().record = Some(Record::of(model));
        self
    }

    /// The values the changed fields had before the change, and the names of the changed fields.
    ///
    /// # Panics
    ///
    /// Panics when the state has already been cloned.
    #[must_use]
    pub fn with_changes(mut self, previous: Map<String, Value>, changed: Vec<String>) -> Self {
        let inner = self.inner();
        inner.previous = previous;
        inner.changed = changed;
        self
    }

    /// The value of the field `name`, as `T`: `None` when the field is missing, null, or not a `T`.
    ///
    /// Text converts to numbers and booleans, and numbers to text.
    ///
    /// ```ignore
    /// let country: Option<i64> = state.get("country_id");
    /// ```
    #[must_use]
    pub fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let value = lock(&self.0.values).get(name).cloned()?;
        read(value)
    }

    /// The raw JSON value of the field, or none when it is missing.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<Value> {
        lock(&self.0.values).get(name).cloned()
    }

    /// The field's text; empty when it is missing, null, or not text, numbers and booleans included.
    #[must_use]
    pub fn string(&self, name: &str) -> String {
        self.get::<String>(name).unwrap_or_default()
    }

    /// Whether the field is checked, or the text `"true"` or `"1"`.
    #[must_use]
    pub fn bool(&self, name: &str) -> bool {
        match self.value(name) {
            Some(Value::Bool(flag)) => flag,
            Some(Value::String(text)) => matches!(text.as_str(), "1" | "true" | "on" | "yes"),
            Some(Value::Number(number)) => number.as_f64().is_some_and(|number| number != 0.0),
            _ => false,
        }
    }

    /// Whether the field has a value: not missing, null, empty text, or an empty list.
    #[must_use]
    pub fn filled(&self, name: &str) -> bool {
        match self.value(name) {
            None | Some(Value::Null) => false,
            Some(Value::String(text)) => !text.is_empty(),
            Some(Value::Array(items)) => !items.is_empty(),
            Some(_) => true,
        }
    }

    /// All of the form's current values.
    #[must_use]
    pub fn values(&self) -> Map<String, Value> {
        lock(&self.0.values).clone()
    }

    /// The value the field had before the change that made the browser ask, as `T`.
    ///
    /// Only the fields in [`changed`](Self::changed) have one.
    #[must_use]
    pub fn old<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        read(self.0.previous.get(name)?.clone())
    }

    /// The fields the user changed since the last answer, in order.
    #[must_use]
    pub fn changed(&self) -> &[String] {
        &self.0.changed
    }

    /// Whether the user changed the field since the last answer.
    #[must_use]
    pub fn was_changed(&self, name: &str) -> bool {
        self.0.changed.iter().any(|changed| changed == name)
    }

    /// Sets a field. The browser applies it unless the user edited that field in the meantime.
    ///
    /// Setting a field does not run its own [`after_state_updated`](crate::Select::after_state_updated)
    /// closures, so closures cannot loop. Selects cleared by a dependency are handled for you.
    ///
    /// # Panics
    ///
    /// Panics when `value` cannot be serialized to JSON.
    pub fn set(&self, name: &str, value: impl Serialize) {
        let value = serde_json::to_value(value).expect("a form value serializes to JSON");
        lock(&self.0.patches).insert(name.to_owned(), value.clone());
        lock(&self.0.values).insert(name.to_owned(), value);
    }

    /// Sets the field to null, which empties it.
    pub fn clear(&self, name: &str) {
        self.set(name, Value::Null);
    }

    /// The request that carries the form's state, for the signed-in user, headers, and the session.
    #[must_use]
    pub fn request(&self) -> &Request {
        &self.0.request
    }

    /// The record being edited, when the form edits one and `M` is its model.
    ///
    /// ```ignore
    /// if let Some(post) = state.record::<Post>() {
    ///     // an edit form
    /// }
    /// ```
    #[must_use]
    pub fn record<M: Model>(&self) -> Option<&M> {
        self.0.record.as_ref()?.model.downcast_ref::<M>()
    }

    /// The key of the record being edited, or none on a create form.
    #[must_use]
    pub fn record_key(&self) -> Option<&Value> {
        self.0.record.as_ref().map(|record| &record.key)
    }

    pub(crate) fn record_values(&self) -> Option<&Map<String, Value>> {
        self.0.record.as_ref().map(Record::values)
    }

    /// The names of the fields set since the state was created.
    pub(crate) fn patched(&self) -> Vec<String> {
        lock(&self.0.patches).keys().cloned().collect()
    }

    /// The values set since the state was created.
    pub(crate) fn patches(&self) -> Map<String, Value> {
        lock(&self.0.patches).clone()
    }
}

/// Reads a JSON value as `T`, converting between text and scalars as forms do.
fn read<T: DeserializeOwned>(value: Value) -> Option<T> {
    if value.is_null() {
        return None;
    }
    if let Ok(read) = serde_json::from_value::<T>(value.clone()) {
        return Some(read);
    }
    match value {
        Value::String(text) => serde_json::from_str::<T>(&text).ok(),
        Value::Number(number) => serde_json::from_value(Value::String(number.to_string())).ok(),
        Value::Bool(flag) => serde_json::from_value(Value::String(flag.to_string())).ok(),
        _ => None,
    }
}
