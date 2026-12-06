//! The core inputs: [`TextInput`], [`Textarea`], [`Select`], [`MultiSelect`] and [`Checkbox`].

use std::future::Future;

use laravel::db::{Builder, Condition};
use laravel::model::{Column, IntoKeys, ManyToMany, Model};
use laravel::validation::Rule;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::create_option::create_option_builder;
use super::{Field, FieldNames, field_builder};
use crate::Component;
use crate::FormState;
use crate::form::condition::Condition as FormCondition;
use crate::form::create_option;

/// A single-line text input.
#[derive(Debug, Clone)]
pub struct TextInput(Field);

field_builder!(TextInput);

impl TextInput {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("text", name).prop("inputType", "text"))
    }

    #[must_use]
    pub fn max_length(self, max: usize) -> Self {
        Self(self.0.prop("maxLength", max).rule(Rule::max_length(max)))
    }

    /// Shows how many characters are typed out of the `max_length`.
    #[must_use]
    pub fn character_count(self) -> Self {
        Self(self.0.prop("characterCount", true))
    }

    #[must_use]
    pub fn min_length(self, min: usize) -> Self {
        self.rule(Rule::min_length(min))
    }

    #[must_use]
    pub fn email(self) -> Self {
        self.input_type("email").rule(Rule::email())
    }

    /// A URL input that accepts `http` and `https` addresses.
    #[must_use]
    pub fn url(self) -> Self {
        self.input_type("url").rule(Rule::url(["http", "https"]))
    }

    /// A telephone input that accepts digits, spaces, and `+ - . ( )`.
    #[must_use]
    pub fn tel(self) -> Self {
        let digits = Rule::regex(r"\A[0-9+\-.()\s]*\z").expect("the telephone pattern is valid");
        self.input_type("tel").rule(digits)
    }

    /// A password input with a button that reveals it. The value never reaches the browser: the edit page
    /// leaves it empty, and a blank value on save is dropped so the stored password stays.
    #[must_use]
    pub fn password(self) -> Self {
        Self(self.0.prop("secret", true)).input_type("password")
    }

    /// Text shown inside the input before the value, such as `"$"` or `"https://"`.
    #[must_use]
    pub fn prefix(self, prefix: impl Into<String>) -> Self {
        Self(self.0.prop("prefix", prefix.into()))
    }

    /// Text shown inside the input after the value, such as `"kg"`.
    #[must_use]
    pub fn suffix(self, suffix: impl Into<String>) -> Self {
        Self(self.0.prop("suffix", suffix.into()))
    }

    /// A number input that rejects non-numeric values.
    #[must_use]
    pub fn numeric(self) -> Self {
        self.input_type("number").rule(Rule::min_value(f64::MIN))
    }

    #[must_use]
    pub fn min_value(self, min: impl Into<f64>) -> Self {
        self.input_type("number").rule(Rule::min_value(min.into()))
    }

    #[must_use]
    pub fn max_value(self, max: impl Into<f64>) -> Self {
        self.input_type("number").rule(Rule::max_value(max.into()))
    }

    fn input_type(self, input_type: &str) -> Self {
        Self(self.0.prop("inputType", input_type))
    }
}

/// A multi-line text input.
#[derive(Debug, Clone)]
pub struct Textarea(Field);

field_builder!(Textarea);

impl Textarea {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("textarea", name).prop("rows", 4))
    }

    #[must_use]
    pub fn rows(self, rows: u32) -> Self {
        Self(self.0.prop("rows", rows))
    }

    #[must_use]
    pub fn max_length(self, max: usize) -> Self {
        self.rule(Rule::max_length(max))
    }
}

/// A dropdown. The submitted value must be one of the options.
#[derive(Debug, Clone)]
pub struct Select(Field);

field_builder!(Select);
create_option_builder!(Select);

impl Select {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("select", name).prop("options", Vec::<Value>::new()))
    }

    /// Static `(value, label)` options; values keep their JSON type.
    #[must_use]
    pub fn options<V: Into<Value>, L: Into<String>>(self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        Self(self.0.options(options))
    }

    /// Offers the rows of `P` as `(key, label_column)`, searched on the server as the user types.
    ///
    /// The page carries only the selected row's label. Needs [`Form::options_url`], or loads every row
    /// like [`preload`](Self::preload). The submitted key must exist, which takes one query.
    #[must_use]
    pub fn relationship<P: Model + Serialize>(self, label_column: &str) -> Self {
        Self(self.0.relationship::<P>(label_column))
    }

    /// Loads every row of a relationship's model into the page, for a table small enough to list.
    #[must_use]
    pub fn preload(self) -> Self {
        Self(self.0.preload())
    }

    /// Offers, and accepts, the related rows of every tenant. In a panel with [`tenant`](crate::Panel::tenant)
    /// a relationship field only offers the current tenant's rows of a tenant-owned model; use this for
    /// the rare field that must reach across tenants.
    #[must_use]
    pub fn without_tenant_scope(self) -> Self {
        Self(self.0.without_tenant_scope())
    }

    /// Options computed from the form's other values, such as the cities of the chosen country.
    ///
    /// The closure runs when the form loads, when a field this select [`reacts_to`](Field::reacts_to)
    /// changes (every live change without one), and when the form is validated, where the value must be one
    /// of the options. A value the new options no longer include is cleared. Replaces
    /// [`options`](Self::options).
    ///
    /// ```ignore
    /// Select::make("city_id")
    ///     .reacts_to("country_id")
    ///     .options_using(|state| async move {
    ///         let cities = City::query().filter(City::country_id.eq(state.get::<i64>("country_id"))).get().await?;
    ///         Ok(cities.into_iter().map(|city| (city.id, city.name)).collect())
    ///     })
    /// ```
    #[must_use]
    pub fn options_using<V, L, F, Fut>(self, options: F) -> Self
    where
        V: Into<Value>,
        L: Into<String>,
        F: Fn(FormState) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Vec<(V, L)>>> + Send + 'static,
    {
        Self(self.0.options_using(options))
    }

    /// Scopes a [`relationship`](Self::relationship) by the form's other values.
    ///
    /// `fields` names the fields the scope reads; they become [`live`](Field::live), and the select's
    /// options refresh when one changes. The closure narrows the related query, and runs for the options
    /// search (which receives just those fields' values), for the first render, and when the form is
    /// validated, where the chosen row must be inside the scope. A value outside the new scope is cleared.
    ///
    /// ```ignore
    /// Select::make("city_id")
    ///     .relationship::<City>("name")
    ///     .depends_on("country_id", |query, state| async move {
    ///         Ok(match state.get::<i64>("country_id") {
    ///             Some(country) => query.filter(col("country_id").eq(country)),
    ///             None => query.filter(col("id").eq(0)),
    ///         })
    ///     })
    /// ```
    #[must_use]
    pub fn depends_on<F, Fut>(self, fields: impl FieldNames, scope: F) -> Self
    where
        F: Fn(Builder, FormState) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Builder>> + Send + 'static,
    {
        Self(self.0.depends_on(fields, scope))
    }
}

/// A searchable multi-select, saved to a many-to-many relation.
///
/// The selected keys travel as a list next to the fields of the resource's `Input`, which does not
/// declare them: [`Form::sync_relations`] writes them to the join table.
#[derive(Debug, Clone)]
pub struct MultiSelect(Field);

field_builder!(MultiSelect);
create_option_builder!(MultiSelect);

impl MultiSelect {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("multiselect", name).prop("options", Vec::<Value>::new()))
    }

    /// Selects rows of the model that `relation`, such as `Post::tags`, points to, shown as `label_column`.
    ///
    /// The join table comes from the relation. Options are searched on the server like
    /// [`Select::relationship`], and every submitted key must exist, which takes one query.
    #[must_use]
    pub fn relationship<P: Model, N: Model, F>(self, relation: F, label_column: &str) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        Self(self.0.many_to_many(relation, label_column))
    }

    /// Loads every row of the related model into the page, for a table small enough to list.
    #[must_use]
    pub fn preload(self) -> Self {
        Self(self.0.preload())
    }

    /// Offers, and accepts, the related rows of every tenant, like [`Select::without_tenant_scope`].
    #[must_use]
    pub fn without_tenant_scope(self) -> Self {
        Self(self.0.without_tenant_scope())
    }

    /// Offers and accepts only the related rows that match `condition`, such as the ones not linked yet.
    pub(crate) fn only(self, condition: Condition) -> Self {
        Self(self.0.only(condition))
    }
}

/// A boolean checkbox.
#[derive(Debug, Clone)]
pub struct Checkbox(Field);

field_builder!(Checkbox);

impl Checkbox {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("checkbox", name))
    }
}
