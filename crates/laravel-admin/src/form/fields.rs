//! The form inputs beyond text, select, and checkbox: toggles, choices, numbers, dates, colors, lists,
//! maps, repeaters, and read-only content.
//!
//! Every builder shares the conditions, live updates, and rules of [`Field`], and works the same in a
//! resource's form and in an action's dialog.

use std::future::Future;

use laravel::model::{Column, IntoKeys, ManyToMany, Model};
use laravel::validation::{Field as RuleField, Rule, RuleError, ValidationRule};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{Component, Field, FieldNames, Form, FormState, Hook, field_builder};
use crate::form::condition::Condition as FormCondition;

/// A switch for a boolean. Saves `true` or `false`, like [`Checkbox`](super::Checkbox).
#[derive(Debug, Clone)]
pub struct Toggle(Field);

field_builder!(Toggle);

impl Toggle {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("toggle", name).default(false))
    }

    /// Text shown next to the switch while it is on.
    #[must_use]
    pub fn on_label(self, label: impl Into<String>) -> Self {
        Self(self.0.prop("onLabel", label.into()))
    }

    /// Text shown next to the switch while it is off.
    #[must_use]
    pub fn off_label(self, label: impl Into<String>) -> Self {
        Self(self.0.prop("offLabel", label.into()))
    }
}

/// One choice out of a few, as radio buttons. The submitted value must be one of the options.
#[derive(Debug, Clone)]
pub struct Radio(Field);

field_builder!(Radio);

impl Radio {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("radio", name).prop("options", Vec::<Value>::new()))
    }

    /// Static `(value, label)` options; values keep their JSON type.
    #[must_use]
    pub fn options<V: Into<Value>, L: Into<String>>(self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        Self(self.0.options(options))
    }

    /// Lays the options out in a row instead of a stack.
    #[must_use]
    pub fn inline(self) -> Self {
        Self(self.0.prop("inline", true))
    }

    /// A line of text under an option, by its value.
    #[must_use]
    pub fn descriptions<V: Into<String>, D: Into<String>>(
        self,
        descriptions: impl IntoIterator<Item = (V, D)>,
    ) -> Self {
        let descriptions: serde_json::Map<String, Value> = descriptions
            .into_iter()
            .map(|(value, text)| (value.into(), Value::String(text.into())))
            .collect();
        Self(self.0.prop("descriptions", descriptions))
    }
}

/// Several choices as checkboxes. Saves a list of the chosen values.
///
/// Offer static [`options`](Self::options), or the rows of a many-to-many [`relationship`](Self::relationship)
/// such as a post's tags, which are saved to the join table like a [`MultiSelect`](super::MultiSelect)'s.
#[derive(Debug, Clone)]
pub struct CheckboxList(Field);

field_builder!(CheckboxList);

impl CheckboxList {
    pub fn make(name: impl Into<String>) -> Self {
        Self(
            Field::new("checkbox-list", name)
                .prop("options", Vec::<Value>::new())
                .prop("multiple", true)
                .default(json!([])),
        )
    }

    /// Static `(value, label)` options; values keep their JSON type.
    #[must_use]
    pub fn options<V: Into<Value>, L: Into<String>>(self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        Self(self.0.options(options))
    }

    /// Offers every row of the model that `relation`, such as `Post::tags`, points to, shown as `label_column`.
    ///
    /// All rows load into the page, so use it for a table small enough to list. Every submitted key must
    /// exist, which takes one query.
    #[must_use]
    pub fn relationship<P: Model, N: Model, F>(self, relation: F, label_column: &str) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        Self(self.0.many_to_many(relation, label_column).preload())
    }

    /// How many columns the checkboxes use on a wide screen.
    #[must_use]
    pub fn columns(self, columns: u32) -> Self {
        Self(self.0.prop("columns", columns.clamp(1, 4)))
    }

    /// At least this many must be chosen.
    #[must_use]
    pub fn min_items(self, min: usize) -> Self {
        Self(self.0.rule(Rule::min_items(min)))
    }

    /// At most this many may be chosen.
    #[must_use]
    pub fn max_items(self, max: usize) -> Self {
        Self(self.0.rule(Rule::max_items(max)))
    }
}

/// Choices as a row of buttons: one at a time, or [`multiple`](Self::multiple).
#[derive(Debug, Clone)]
pub struct ToggleButtons(Field);

field_builder!(ToggleButtons);

impl ToggleButtons {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("toggle-buttons", name).prop("options", Vec::<Value>::new()))
    }

    /// Static `(value, label)` options; values keep their JSON type.
    #[must_use]
    pub fn options<V: Into<Value>, L: Into<String>>(self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        Self(self.0.options(options))
    }

    /// Lets the user press several buttons. Saves a list of the chosen values.
    #[must_use]
    pub fn multiple(self) -> Self {
        Self(self.0.prop("multiple", true).default(json!([])))
    }
}

/// A number input, with `min`, `max`, and `step`. The value travels as the text the user typed, so a
/// decimal keeps its digits.
#[derive(Debug, Clone)]
pub struct NumberInput(Field);

field_builder!(NumberInput);

impl NumberInput {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("number", name).rule(Rule::min_value(f64::MIN)))
    }

    /// The smallest value allowed.
    #[must_use]
    pub fn min(self, min: impl Into<f64>) -> Self {
        let min = min.into();
        Self(self.0.prop("min", min).rule(Rule::min_value(min)))
    }

    /// The largest value allowed.
    #[must_use]
    pub fn max(self, max: impl Into<f64>) -> Self {
        let max = max.into();
        Self(self.0.prop("max", max).rule(Rule::max_value(max)))
    }

    /// The step of the browser's arrows, and of the values it accepts.
    #[must_use]
    pub fn step(self, step: impl Into<f64>) -> Self {
        Self(self.0.prop("step", step.into()))
    }

    /// Whole numbers only.
    #[must_use]
    pub fn integer(self) -> Self {
        Self(self.0.prop("step", 1).rule(Rule::decimal(0)))
    }

    /// Text shown inside the input before the value, such as `"$"`.
    #[must_use]
    pub fn prefix(self, prefix: impl Into<String>) -> Self {
        Self(self.0.prop("prefix", prefix.into()))
    }

    /// Text shown inside the input after the value, such as `"kg"`.
    #[must_use]
    pub fn suffix(self, suffix: impl Into<String>) -> Self {
        Self(self.0.prop("suffix", suffix.into()))
    }
}

/// Rejects a date or time that sorts before `min` or after `max`, comparing as ISO text, so a date bound
/// takes in the whole day.
struct Bounds {
    min: Option<String>,
    max: Option<String>,
}

impl ValidationRule for Bounds {
    async fn validate(&self, field: &RuleField<'_>) -> Result<(), RuleError> {
        let Some(value) = field.value.and_then(|value| value.as_str()) else {
            return Ok(());
        };
        let prefix = |bound: &str| value.get(..bound.len().min(value.len())).unwrap_or(value).to_owned();
        if let Some(min) = &self.min
            && prefix(min).as_str() < min.as_str()
        {
            return Err(RuleError::invalid(crate::i18n::lang::trans_with(
                "validation.date_min",
                [
                    ("label", crate::i18n::lang::label(&field.label())),
                    ("min", min.clone()),
                ],
            )));
        }
        if let Some(max) = &self.max
            && prefix(max).as_str() > max.as_str()
        {
            return Err(RuleError::invalid(crate::i18n::lang::trans_with(
                "validation.date_max",
                [
                    ("label", crate::i18n::lang::label(&field.label())),
                    ("max", max.clone()),
                ],
            )));
        }
        Ok(())
    }
}

macro_rules! date_builder {
    ($name:ident) => {
        impl $name {
            /// The earliest value allowed, as ISO text such as `"2026-01-01"`.
            #[must_use]
            pub fn min(self, min: impl Into<String>) -> Self {
                Self(self.0.prop("min", min.into()))
            }

            /// The latest value allowed, as ISO text such as `"2026-12-31"`.
            #[must_use]
            pub fn max(self, max: impl Into<String>) -> Self {
                Self(self.0.prop("max", max.into()))
            }
        }
    };
}

impl Field {
    /// The rule for the `min` and `max` a date input was given, which the calendar enforces too.
    pub(super) fn bounds(&self) -> Option<Rule> {
        let bound = |side: &str| self.props.get(side).and_then(Value::as_str).map(str::to_owned);
        let (min, max) = (bound("min"), bound("max"));
        (matches!(self.kind.as_str(), "date" | "datetime") && (min.is_some() || max.is_some()))
            .then(|| Rule::custom(Bounds { min, max }))
    }
}

/// A calendar date, picked from a popover calendar. Saves `YYYY-MM-DD`, which decodes into a
/// `laravel::time::civil::Date`.
#[derive(Debug, Clone)]
pub struct DatePicker(Field);

field_builder!(DatePicker);
date_builder!(DatePicker);

impl DatePicker {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("date", name).rule(Rule::date()))
    }

    /// Today or later.
    #[must_use]
    pub fn min_today(self) -> Self {
        self.rule(Rule::today_or_after())
    }

    /// Today or earlier.
    #[must_use]
    pub fn max_today(self) -> Self {
        self.rule(Rule::today_or_before())
    }
}

/// A date and time, picked from a popover calendar and a time input, in the panel's or the field's [`timezone`](Self::timezone), UTC by default. Saves an RFC 3339 timestamp such as
/// `2026-12-02T10:30:00Z`, which decodes into a `laravel::time::Timestamp`.
#[derive(Debug, Clone)]
pub struct DateTimePicker(Field);

field_builder!(DateTimePicker);
date_builder!(DateTimePicker);

impl DateTimePicker {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("datetime", name).rule(Rule::datetime()))
    }

    /// Edits the value in the IANA zone `timezone`, such as `Europe/Berlin`, instead of the panel's.
    /// The saved value stays UTC.
    ///
    /// # Panics
    ///
    /// Panics when `timezone` is not a known zone.
    #[must_use]
    pub fn timezone(self, timezone: impl Into<String>) -> Self {
        Self(self.0.prop("timezone", crate::i18n::timezone::checked(timezone)))
    }

    /// Edits the value in the browser's own zone. The saved value stays UTC.
    #[must_use]
    pub fn browser_timezone(self) -> Self {
        Self(self.0.prop("timezone", crate::i18n::timezone::BROWSER))
    }
}

/// A time of day, from the browser's own time input. Saves `HH:MM`.
#[derive(Debug, Clone)]
pub struct TimePicker(Field);

field_builder!(TimePicker);

impl TimePicker {
    pub fn make(name: impl Into<String>) -> Self {
        let time = Rule::regex(r"\A([01][0-9]|2[0-3]):[0-5][0-9](:[0-5][0-9])?\z").expect("the time pattern is valid");
        Self(Field::new("time", name).rule(time))
    }

    /// Lets the user enter seconds too; saves `HH:MM:SS`.
    #[must_use]
    pub fn seconds(self) -> Self {
        Self(self.0.prop("seconds", true))
    }
}

/// A color, saved as `#rrggbb`.
#[derive(Debug, Clone)]
pub struct ColorPicker(Field);

field_builder!(ColorPicker);

impl ColorPicker {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("color", name).rule(Rule::hex_color()))
    }

    /// Colors offered as one-click swatches next to the picker.
    #[must_use]
    pub fn swatches<C: Into<String>>(self, colors: impl IntoIterator<Item = C>) -> Self {
        let colors: Vec<String> = colors.into_iter().map(Into::into).collect();
        Self(self.0.prop("swatches", colors))
    }
}

/// Free-form tags the user types, each confirmed with Enter or a comma. Saves a list of text, which fits a
/// JSON column.
#[derive(Debug, Clone)]
pub struct TagsInput(Field);

field_builder!(TagsInput);

impl TagsInput {
    pub fn make(name: impl Into<String>) -> Self {
        let mut field = Field::new("tags", name).prop("multiple", true).default(json!([]));
        field.each_rules = vec![Rule::string(), Rule::max_length(255)];
        Self(field)
    }

    /// Tags offered while typing.
    #[must_use]
    pub fn suggestions<T: Into<String>>(self, tags: impl IntoIterator<Item = T>) -> Self {
        let tags: Vec<String> = tags.into_iter().map(Into::into).collect();
        Self(self.0.prop("suggestions", tags))
    }

    /// At most this many tags.
    #[must_use]
    pub fn max_tags(self, max: usize) -> Self {
        Self(self.0.prop("maxTags", max).rule(Rule::max_items(max)))
    }

    /// At least this many tags.
    #[must_use]
    pub fn min_tags(self, min: usize) -> Self {
        Self(self.0.rule(Rule::min_items(min)))
    }

    /// At most this many characters in each tag. Defaults to 255.
    #[must_use]
    pub fn tag_max_length(mut self, max: usize) -> Self {
        self.0.each_rules = vec![Rule::string(), Rule::max_length(max)];
        self
    }
}

/// An editor for a map of text to text, saved as a JSON object.
#[derive(Debug, Clone)]
pub struct KeyValue(Field);

field_builder!(KeyValue);

impl KeyValue {
    pub fn make(name: impl Into<String>) -> Self {
        let mut field = Field::new("key-value", name).default(json!({}));
        field.each_rules = vec![Rule::string()];
        field.keyed = true;
        Self(field)
    }

    /// The headings of the two columns. Default to "Key" and "Value".
    #[must_use]
    pub fn labels(self, key: impl Into<String>, value: impl Into<String>) -> Self {
        Self(self.0.prop("keyLabel", key.into()).prop("valueLabel", value.into()))
    }

    /// The text of the button that adds a row.
    #[must_use]
    pub fn add_label(self, label: impl Into<String>) -> Self {
        Self(self.0.prop("addLabel", label.into()))
    }

    /// At most this many rows.
    #[must_use]
    pub fn max_items(self, max: usize) -> Self {
        Self(self.0.prop("maxItems", max).rule(Rule::max_items(max)))
    }
}

/// A list of items that each have the same fields, saved as a JSON list of objects.
///
/// Each item is validated with the rules of the repeater's own fields, and a failure is reported under
/// the item's path, such as `items.2.name`. Conditions inside the repeater read the item's own values.
///
/// ```ignore
/// Repeater::make("links")
///     .item_label("title")
///     .min_items(1)
///     .schema([TextInput::make("title").required(), TextInput::make("url").url().required()])
/// ```
#[derive(Debug, Clone)]
pub struct Repeater(Field);

field_builder!(Repeater);

impl Repeater {
    pub fn make(name: impl Into<String>) -> Self {
        let mut field = Field::new("repeater", name)
            .default(json!([]))
            .prop("reorderable", true);
        field.nested = Some(Box::new(Form::make()));
        Self(field)
    }

    /// The fields of each item, replacing any set before.
    #[must_use]
    pub fn schema<C: Into<Component>>(mut self, components: impl IntoIterator<Item = C>) -> Self {
        let columns = self.0.nested.as_ref().and_then(|form| form.columns);
        let mut form = Form::make().schema(components);
        form.columns = columns;
        self.0.nested = Some(Box::new(form));
        self
    }

    /// The columns of the grid inside each item.
    #[must_use]
    pub fn columns(mut self, columns: u32) -> Self {
        if let Some(form) = &mut self.0.nested {
            form.columns = Some(columns.clamp(1, 6));
        }
        self
    }

    /// The field whose value titles each item, such as `"title"`.
    #[must_use]
    pub fn item_label(self, field: impl Into<String>) -> Self {
        Self(self.0.prop("itemLabel", field.into()))
    }

    /// The text of the button that adds an item. Defaults to "Add item".
    #[must_use]
    pub fn add_label(self, label: impl Into<String>) -> Self {
        Self(self.0.prop("addLabel", label.into()))
    }

    /// At least this many items.
    #[must_use]
    pub fn min_items(self, min: usize) -> Self {
        Self(self.0.prop("minItems", min).rule(Rule::min_items(min)))
    }

    /// At most this many items.
    #[must_use]
    pub fn max_items(self, max: usize) -> Self {
        Self(self.0.prop("maxItems", max).rule(Rule::max_items(max)))
    }

    /// Whether items have buttons that move them up and down. On by default.
    #[must_use]
    pub fn reorderable(self, reorderable: bool) -> Self {
        Self(self.0.prop("reorderable", reorderable))
    }
}

/// A value the form carries without showing it.
#[derive(Debug, Clone)]
pub struct Hidden(Field);

field_builder!(Hidden);

impl Hidden {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("hidden", name))
    }
}

/// Read-only text inside the form, with no value to validate or save. Its text can follow other fields:
/// name them with [`reacts_to`](Self::reacts_to), and the text refreshes as the user types.
///
/// ```ignore
/// Placeholder::make("total")
///     .reacts_to(["price", "quantity"])
///     .content_using(|state| async move {
///         Ok(format!("${:.2}", state.get::<f64>("price").unwrap_or(0.0) * state.get::<f64>("quantity").unwrap_or(0.0)))
///     })
/// ```
#[derive(Debug, Clone)]
pub struct Placeholder(Field);

field_builder!(Placeholder);

impl Placeholder {
    pub fn make(name: impl Into<String>) -> Self {
        Self(Field::new("placeholder", name).prop("content", ""))
    }

    /// Fixed text.
    #[must_use]
    pub fn content(self, content: impl Into<String>) -> Self {
        Self(self.0.prop("content", content.into()))
    }

    /// Text computed from the form's values, when the form loads and when a field this placeholder
    /// [`reacts_to`](Self::reacts_to) changes.
    #[must_use]
    pub fn content_using<F, Fut>(self, content: F) -> Self
    where
        F: Fn(FormState) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<String>> + Send + 'static,
    {
        let mut field = self.0;
        let hook: Hook<String> = std::sync::Arc::new(move |state| Box::pin(content(state)));
        field.reactive.content = Some(hook);
        Self(field)
    }
}
