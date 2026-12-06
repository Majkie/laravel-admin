//! Conditions over a form's values: [`field`] and [`Condition`].
//!
//! A condition is a small serializable expression over other fields' values. The frontend evaluates it
//! instantly, without a round trip, to show, disable, or require a field; the server evaluates the same
//! expression when the form is validated, so a hidden field is never required and its submitted value is
//! ignored. One definition drives both.
//!
//! ```
//! use laravel_admin::field;
//!
//! let scheduled = field("status").eq("scheduled") & field("channel").filled();
//! let shown = field("kind").is_in(["video", "podcast"]) | !field("title").blank();
//!
//! let values = serde_json::json!({ "status": "scheduled", "channel": "news" });
//! assert!(scheduled.eval(values.as_object().unwrap()));
//! # let _ = shown;
//! ```
//!
//! # Comparing values
//!
//! The frontend and the server compare scalars by their text, so a select's number `1`, the text `"1"`
//! and the form's `?field=1` are all equal, and `true` equals `"true"`. A value is *blank* when it is
//! missing, null, an empty string, or an empty list; `false` and `0` are filled. `gt`, `gte`, `lt` and
//! `lte` compare numbers when both sides are numeric, and text otherwise, which orders ISO dates.

use std::collections::BTreeSet;
use std::ops::{BitAnd, BitOr, Not};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Starts a [`Condition`] on the value of the form field `name`.
///
/// ```
/// use laravel_admin::field;
///
/// let published = field("status").eq("published");
/// let has_author = field("author_id").filled();
/// ```
pub fn field(name: impl Into<String>) -> FieldRef {
    FieldRef(name.into())
}

/// A field named in a [`Condition`]; call a comparison on it to get one.
#[derive(Debug, Clone)]
pub struct FieldRef(String);

impl FieldRef {
    fn with_value(self, op: Op, value: impl Into<Value>) -> Condition {
        let (field, value) = (self.0, value.into());
        Condition(match op {
            Op::Eq => Node::Eq { field, value },
            Op::Ne => Node::Ne { field, value },
            Op::Gt => Node::Gt { field, value },
            Op::Gte => Node::Gte { field, value },
            Op::Lt => Node::Lt { field, value },
            Op::Lte => Node::Lte { field, value },
            Op::Contains => Node::Contains { field, value },
        })
    }

    /// The field's value equals `value`, compared as text.
    #[must_use]
    pub fn eq(self, value: impl Into<Value>) -> Condition {
        self.with_value(Op::Eq, value)
    }

    /// The field's value does not equal `value`.
    #[must_use]
    pub fn ne(self, value: impl Into<Value>) -> Condition {
        self.with_value(Op::Ne, value)
    }

    /// The field's value is one of `values`. For a list value, such as a multi-select, any item is.
    #[must_use]
    pub fn is_in<V: Into<Value>>(self, values: impl IntoIterator<Item = V>) -> Condition {
        Condition(Node::In {
            field: self.0,
            values: values.into_iter().map(Into::into).collect(),
        })
    }

    /// The field's value is none of `values`.
    #[must_use]
    pub fn not_in<V: Into<Value>>(self, values: impl IntoIterator<Item = V>) -> Condition {
        !self.is_in(values)
    }

    /// The field has a value: it is not blank.
    #[must_use]
    pub fn filled(self) -> Condition {
        Condition(Node::Filled { field: self.0 })
    }

    /// The field has no value: it is missing, null, empty text, or an empty list.
    #[must_use]
    pub fn blank(self) -> Condition {
        Condition(Node::Blank { field: self.0 })
    }

    /// The field is a checked checkbox, or equals `true`.
    #[must_use]
    pub fn is_true(self) -> Condition {
        self.eq(true)
    }

    /// The field is an unchecked checkbox, or anything but `true`.
    #[must_use]
    pub fn is_false(self) -> Condition {
        self.ne(true)
    }

    /// The field's number or text is greater than `value`.
    #[must_use]
    pub fn gt(self, value: impl Into<Value>) -> Condition {
        self.with_value(Op::Gt, value)
    }

    /// The field's number or text is at least `value`.
    #[must_use]
    pub fn gte(self, value: impl Into<Value>) -> Condition {
        self.with_value(Op::Gte, value)
    }

    /// The field's number or text is less than `value`.
    #[must_use]
    pub fn lt(self, value: impl Into<Value>) -> Condition {
        self.with_value(Op::Lt, value)
    }

    /// The field's number or text is at most `value`.
    #[must_use]
    pub fn lte(self, value: impl Into<Value>) -> Condition {
        self.with_value(Op::Lte, value)
    }

    /// The field's list has an item equal to `value`, or its text contains `value`.
    #[must_use]
    pub fn contains(self, value: impl Into<Value>) -> Condition {
        self.with_value(Op::Contains, value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
    Contains,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Node {
    Eq { field: String, value: Value },
    Ne { field: String, value: Value },
    Gt { field: String, value: Value },
    Gte { field: String, value: Value },
    Lt { field: String, value: Value },
    Lte { field: String, value: Value },
    Contains { field: String, value: Value },
    In { field: String, values: Vec<Value> },
    Filled { field: String },
    Blank { field: String },
    And { conditions: Vec<Node> },
    Or { conditions: Vec<Node> },
    Not { condition: Box<Node> },
}

/// A serializable expression over a form's values; see the [module docs](self).
///
/// Combine conditions with [`and`](Self::and), [`or`](Self::or) and [`not`](Self::not), or with the
/// operators `&`, `|` and `!`. It serializes to the JSON the frontend evaluates, such as
/// `{ "op": "eq", "field": "status", "value": "published" }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Condition(Node);

impl Condition {
    /// Holds when both conditions hold.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        Self::all([self, other])
    }

    /// Holds when either condition holds.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        Self::any([self, other])
    }

    /// Holds when every condition holds, and for none at all.
    #[must_use]
    pub fn all(conditions: impl IntoIterator<Item = Self>) -> Self {
        let mut flat = Vec::new();
        for condition in conditions {
            match condition.0 {
                Node::And { conditions } => flat.extend(conditions),
                other => flat.push(other),
            }
        }
        Self(Node::And { conditions: flat })
    }

    /// Holds when any condition holds, and never for none at all.
    #[must_use]
    pub fn any(conditions: impl IntoIterator<Item = Self>) -> Self {
        let mut flat = Vec::new();
        for condition in conditions {
            match condition.0 {
                Node::Or { conditions } => flat.extend(conditions),
                other => flat.push(other),
            }
        }
        Self(Node::Or { conditions: flat })
    }

    /// Holds when this condition does not.
    #[must_use]
    #[allow(clippy::should_implement_trait)]
    pub fn not(self) -> Self {
        match self.0 {
            Node::Not { condition } => Self(*condition),
            other => Self(Node::Not {
                condition: Box::new(other),
            }),
        }
    }

    /// Evaluates the condition against a form's values, by field name.
    #[must_use]
    pub fn eval(&self, values: &Map<String, Value>) -> bool {
        self.0.eval(values)
    }

    /// The names of the fields the condition reads.
    #[must_use]
    pub fn fields(&self) -> BTreeSet<&str> {
        let mut names = BTreeSet::new();
        self.0.collect(&mut names);
        names
    }
}

impl BitAnd for Condition {
    type Output = Self;

    fn bitand(self, other: Self) -> Self {
        self.and(other)
    }
}

impl BitOr for Condition {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        self.or(other)
    }
}

impl Not for Condition {
    type Output = Self;

    fn not(self) -> Self {
        Self::not(self)
    }
}

impl Node {
    fn eval(&self, values: &Map<String, Value>) -> bool {
        match self {
            Self::Eq { field, value } => compare(Op::Eq, values.get(field), value),
            Self::Ne { field, value } => compare(Op::Ne, values.get(field), value),
            Self::Gt { field, value } => compare(Op::Gt, values.get(field), value),
            Self::Gte { field, value } => compare(Op::Gte, values.get(field), value),
            Self::Lt { field, value } => compare(Op::Lt, values.get(field), value),
            Self::Lte { field, value } => compare(Op::Lte, values.get(field), value),
            Self::Contains { field, value } => compare(Op::Contains, values.get(field), value),
            Self::In { field, values: wanted } => {
                let actual = values.get(field);
                let matches = |item: &Value| wanted.iter().any(|wanted| same(item, wanted));
                match actual {
                    Some(Value::Array(items)) => items.iter().any(matches),
                    Some(actual) => matches(actual),
                    None => matches(&Value::Null),
                }
            }
            Self::Filled { field } => !is_blank(values.get(field)),
            Self::Blank { field } => is_blank(values.get(field)),
            Self::And { conditions } => conditions.iter().all(|condition| condition.eval(values)),
            Self::Or { conditions } => conditions.iter().any(|condition| condition.eval(values)),
            Self::Not { condition } => !condition.eval(values),
        }
    }

    fn collect<'a>(&'a self, names: &mut BTreeSet<&'a str>) {
        match self {
            Self::Eq { field, .. }
            | Self::Ne { field, .. }
            | Self::Gt { field, .. }
            | Self::Gte { field, .. }
            | Self::Lt { field, .. }
            | Self::Lte { field, .. }
            | Self::Contains { field, .. }
            | Self::In { field, .. }
            | Self::Filled { field }
            | Self::Blank { field } => {
                names.insert(field);
            }
            Self::And { conditions } | Self::Or { conditions } => {
                conditions.iter().for_each(|condition| condition.collect(names));
            }
            Self::Not { condition } => condition.collect(names),
        }
    }
}

fn is_blank(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => text.is_empty(),
        Some(Value::Array(items)) => items.is_empty(),
        Some(_) => false,
    }
}

/// A scalar as text, the way the frontend's `String(value)` writes it; none for lists and objects.
fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some(String::new()),
        Value::String(text) => Some(text.clone()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Number(number) => Some(match number.as_f64() {
            Some(float) if float.fract() == 0.0 && float.abs() < 1e15 => format!("{float:.0}"),
            _ => number.to_string(),
        }),
        _ => None,
    }
}

fn same(left: &Value, right: &Value) -> bool {
    matches!((scalar(left), scalar(right)), (Some(left), Some(right)) if left == right)
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) if !text.trim().is_empty() => text.trim().parse().ok(),
        _ => None,
    }
}

fn compare(op: Op, actual: Option<&Value>, expected: &Value) -> bool {
    let actual = actual.unwrap_or(&Value::Null);
    match op {
        Op::Eq => same(actual, expected),
        Op::Ne => !same(actual, expected),
        Op::Contains => match actual {
            Value::Array(items) => items.iter().any(|item| same(item, expected)),
            Value::String(text) => scalar(expected).is_some_and(|needle| text.contains(&needle)),
            _ => false,
        },
        Op::Gt | Op::Gte | Op::Lt | Op::Lte => {
            if is_blank(Some(actual)) {
                return false;
            }
            let ordering = match (number(actual), number(expected)) {
                (Some(left), Some(right)) => left.partial_cmp(&right),
                _ => match (scalar(actual), scalar(expected)) {
                    (Some(left), Some(right)) => Some(left.cmp(&right)),
                    _ => None,
                },
            };
            ordering.is_some_and(|ordering| match op {
                Op::Gt => ordering.is_gt(),
                Op::Gte => ordering.is_ge(),
                Op::Lt => ordering.is_lt(),
                _ => ordering.is_le(),
            })
        }
    }
}
