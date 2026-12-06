//! Filters beyond the dropdown: [`DateRangeFilter`] and the nested [`QueryBuilder`].
//!
//! Both read one query parameter, like every filter (`filters[created_at]=last_7_days`,
//! `filters[query]={"op":"and","items":[..]}`), and compile it to a typed [`Condition`]: a value from the
//! request only ever reaches the database as a bound parameter, and a column or operator that the filter was
//! not built with is dropped instead of used.

use laravel::db::{self, Condition, col};
use laravel::model::{IntoKeys, ManyToMany, Model};
use laravel::time::tz::TimeZone;
use laravel::time::{ToSpan, civil};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::form::choice::{Choice, CountLoader, Pivot, has_column, text, to_db};
use crate::support::text::humanize;
use crate::table::ChoiceLoader;
use crate::table::TypeId;
use crate::table::qualified;

const MAX_DEPTH: usize = 4;
const MAX_CONSTRAINTS: usize = 40;

#[derive(Debug, Clone, Default)]
pub(crate) struct DayScope {
    zone: Option<String>,
    calendar: bool,
}

impl DayScope {
    fn zone(&self) -> Option<laravel::time::tz::TimeZone> {
        if self.calendar && self.zone.is_none() {
            return None;
        }
        crate::i18n::timezone::resolve(self.zone.as_deref())
    }
}

#[derive(Debug, Clone)]
pub(super) enum FilterKind {
    Select,
    DateRange(Vec<DatePreset>, DayScope),
    Query(Vec<QueryField>),
    Trashed,
}

impl FilterKind {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Select | Self::Trashed => "select",
            Self::DateRange(..) => "date_range",
            Self::Query(_) => "query",
        }
    }
}

impl Filter {
    pub(super) fn config(&self) -> Option<Value> {
        match &self.kind {
            FilterKind::Select | FilterKind::Trashed => None,
            FilterKind::DateRange(presets, _) => Some(json!({
                "presets": presets.iter().map(|preset| json!({ "value": preset.slug(), "label": preset.label() })).collect::<Vec<_>>(),
            })),
            FilterKind::Query(fields) => Some(json!({
                "fields": fields.iter().map(QueryField::config).collect::<Vec<_>>(),
                "maxDepth": MAX_DEPTH,
            })),
        }
    }

    pub(super) fn resolve_typed(&self, requested: Option<&str>) -> Option<ResolvedFilter> {
        let applied = match &self.kind {
            FilterKind::Select => return None,
            FilterKind::Trashed => {
                return Some(ResolvedFilter {
                    options: self.options.clone(),
                    applied: requested
                        .filter(|value| matches!(*value, "with" | "only"))
                        .map(|value| Value::String(value.to_owned())),
                    options_url: None,
                });
            }
            FilterKind::DateRange(presets, scope) => requested
                .and_then(|value| DateRange::parse(value, presets, scope.zone().as_ref()))
                .map(|range| Value::String(range.to_string())),
            FilterKind::Query(fields) => requested
                .and_then(|value| serde_json::from_str::<Value>(value).ok())
                .and_then(|value| Node::parse(&value, fields, 0, &mut 0))
                .map(|node| Value::String(node.to_json(fields).to_string())),
        };
        Some(ResolvedFilter {
            options: Vec::new(),
            applied,
            options_url: None,
        })
    }

    pub(super) fn apply_typed<M: Model>(&self, query: db::Builder<M>, value: &Value) -> db::Builder<M> {
        let condition = match &self.kind {
            FilterKind::Select => None,
            FilterKind::Trashed => (value.as_str() == Some("only") && has_column::<M>(super::trashed::COLUMN))
                .then(|| col(super::qualified::<M>(super::trashed::COLUMN)).is_not_null()),
            FilterKind::DateRange(presets, scope) => {
                let zone = scope.zone();
                DateRange::parse(&text(value), presets, zone.as_ref())
                    .filter(|_| has_column::<M>(&self.name))
                    .map(|range| range.condition(&self.name, zone.as_ref()))
            }
            FilterKind::Query(fields) => serde_json::from_str::<Value>(&text(value))
                .ok()
                .and_then(|value| Node::parse(&value, fields, 0, &mut 0))
                .and_then(|node| node.condition::<M>(fields, crate::i18n::timezone::resolve(None).as_ref())),
        };
        match condition {
            Some(condition) => query.filter(condition),
            None => query,
        }
    }
}

/// A shortcut of a [`DateRangeFilter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatePreset {
    Today,
    Yesterday,
    Last7Days,
    Last30Days,
    ThisMonth,
    LastMonth,
    ThisYear,
}

impl DatePreset {
    const ALL: [Self; 7] = [
        Self::Today,
        Self::Yesterday,
        Self::Last7Days,
        Self::Last30Days,
        Self::ThisMonth,
        Self::LastMonth,
        Self::ThisYear,
    ];

    fn slug(self) -> &'static str {
        match self {
            Self::Today => "today",
            Self::Yesterday => "yesterday",
            Self::Last7Days => "last_7_days",
            Self::Last30Days => "last_30_days",
            Self::ThisMonth => "this_month",
            Self::LastMonth => "last_month",
            Self::ThisYear => "this_year",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Today => "Today",
            Self::Yesterday => "Yesterday",
            Self::Last7Days => "Last 7 days",
            Self::Last30Days => "Last 30 days",
            Self::ThisMonth => "This month",
            Self::LastMonth => "Last month",
            Self::ThisYear => "This year",
        }
    }

    fn range(self, today: civil::Date) -> (civil::Date, civil::Date) {
        let back = |days: i64| today.checked_sub(days.days()).unwrap_or(today);
        match self {
            Self::Today => (today, today),
            Self::Yesterday => (back(1), back(1)),
            Self::Last7Days => (back(6), today),
            Self::Last30Days => (back(29), today),
            Self::ThisMonth => (today.first_of_month(), today.last_of_month()),
            Self::LastMonth => {
                let last = today.first_of_month().checked_sub(1.days()).unwrap_or(today);
                (last.first_of_month(), last)
            }
            Self::ThisYear => (today.first_of_year(), today.last_of_year()),
        }
    }
}

/// The requested days, from a preset or from `from..to` where either side may be empty.
struct DateRange {
    preset: Option<DatePreset>,
    from: Option<civil::Date>,
    to: Option<civil::Date>,
}

impl DateRange {
    fn parse(value: &str, presets: &[DatePreset], zone: Option<&laravel::time::tz::TimeZone>) -> Option<Self> {
        if let Some(preset) = presets.iter().find(|preset| preset.slug() == value) {
            let (from, to) = preset.range(crate::i18n::timezone::today(zone));
            return Some(Self {
                preset: Some(*preset),
                from: Some(from),
                to: Some(to),
            });
        }
        let (from, to) = value.split_once("..")?;
        let day = |text: &str| match text.trim() {
            "" => Ok(None),
            text => text.parse::<civil::Date>().map(Some),
        };
        let (from, to) = (day(from).ok()?, day(to).ok()?);
        (from.is_some() || to.is_some()).then_some(Self { preset: None, from, to })
    }

    fn condition(&self, column: &str, zone: Option<&laravel::time::tz::TimeZone>) -> Condition {
        crate::i18n::timezone::between(column, self.from, self.to, zone)
    }
}

impl std::fmt::Display for DateRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(preset) = self.preset {
            return f.write_str(preset.slug());
        }
        let day = |day: Option<civil::Date>| day.map(|day| day.to_string()).unwrap_or_default();
        write!(f, "{}..{}", day(self.from), day(self.to))
    }
}

/// Keeps the rows whose date column falls in a range chosen from presets, or from two dates.
///
/// ```ignore
/// table.filter(DateRangeFilter::make("created_at").label("Created"))
/// ```
///
/// The request carries a preset (`filters[created_at]=last_7_days`) or `from..to` as `YYYY-MM-DD`.
/// Presets are resolved against today in the panel's time zone (or the filter's own
/// [`timezone`](Self::timezone)), and a timestamp column is compared by the days of that zone: the range
/// becomes UTC bounds in the query. Without a zone the stored UTC day is compared. Use
/// [`calendar_dates`](Self::calendar_dates) for a `DATE` column.
#[derive(Debug, Clone)]
pub struct DateRangeFilter(Filter);

impl DateRangeFilter {
    pub fn make(name: impl Into<String>) -> Self {
        let name = name.into();
        Self(Filter::of(
            name.clone(),
            humanize(&name),
            FilterKind::DateRange(DatePreset::ALL.to_vec(), DayScope::default()),
        ))
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.0.label = label.into();
        self
    }

    /// Offers these shortcuts, in this order, instead of all of them.
    #[must_use]
    pub fn presets(mut self, presets: impl IntoIterator<Item = DatePreset>) -> Self {
        let scope = match &self.0.kind {
            FilterKind::DateRange(_, scope) => scope.clone(),
            _ => DayScope::default(),
        };
        self.0.kind = FilterKind::DateRange(presets.into_iter().collect(), scope);
        self
    }

    /// Resolves "today" and the days of a range in the IANA zone `timezone`, such as `Europe/Berlin`,
    /// instead of the panel's.
    ///
    /// # Panics
    ///
    /// Panics when `timezone` is not a known zone.
    #[must_use]
    pub fn timezone(mut self, timezone: impl Into<String>) -> Self {
        let timezone = crate::i18n::timezone::checked(timezone);
        if let FilterKind::DateRange(_, scope) = &mut self.0.kind {
            scope.zone = Some(timezone);
        }
        self
    }

    /// The column holds calendar dates (a `DATE` column), so its stored day is compared as it is, in no zone.
    #[must_use]
    pub fn calendar_dates(mut self) -> Self {
        if let FilterKind::DateRange(_, scope) = &mut self.0.kind {
            scope.calendar = true;
        }
        self
    }
}

pub(crate) fn all_presets() -> Vec<DatePreset> {
    DatePreset::ALL.to_vec()
}

pub(crate) fn preset_slug(preset: DatePreset) -> &'static str {
    preset.slug()
}

pub(crate) fn preset_label(preset: DatePreset) -> &'static str {
    preset.label()
}

pub(crate) fn parse_range(value: &str, presets: &[DatePreset]) -> Option<(Option<civil::Date>, Option<civil::Date>)> {
    let zone = crate::i18n::timezone::resolve(None);
    DateRange::parse(value, presets, zone.as_ref()).map(|range| (range.from, range.to))
}

impl From<DateRangeFilter> for Filter {
    fn from(filter: DateRangeFilter) -> Self {
        filter.0
    }
}

#[derive(Debug, Clone)]
pub(super) struct QueryField {
    name: String,
    label: String,
    kind: FieldKind,
    calendar: bool,
}

#[derive(Debug, Clone)]
enum FieldKind {
    Text,
    Number,
    Date,
    Boolean,
    Select(Vec<Choice>),
    Exists(Existence),
}

#[derive(Debug, Clone)]
enum Existence {
    Pivot(Pivot),
    Children(CountLoader),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operator {
    Contains,
    NotContains,
    Equals,
    NotEquals,
    StartsWith,
    EndsWith,
    IsEmpty,
    IsNotEmpty,
    Gt,
    Gte,
    Lt,
    Lte,
    On,
    Before,
    After,
    OnOrBefore,
    OnOrAfter,
    IsTrue,
    IsFalse,
    Is,
    IsNot,
    Exists,
    NotExists,
}

impl Operator {
    const ALL: [(Self, &'static str, &'static str); 23] = [
        (Self::Contains, "contains", "contains"),
        (Self::NotContains, "not_contains", "does not contain"),
        (Self::Equals, "equals", "equals"),
        (Self::NotEquals, "not_equals", "does not equal"),
        (Self::StartsWith, "starts_with", "starts with"),
        (Self::EndsWith, "ends_with", "ends with"),
        (Self::IsEmpty, "is_empty", "is empty"),
        (Self::IsNotEmpty, "is_not_empty", "is not empty"),
        (Self::Gt, "gt", "is greater than"),
        (Self::Gte, "gte", "is at least"),
        (Self::Lt, "lt", "is less than"),
        (Self::Lte, "lte", "is at most"),
        (Self::On, "on", "is on"),
        (Self::Before, "before", "is before"),
        (Self::After, "after", "is after"),
        (Self::OnOrBefore, "on_or_before", "is on or before"),
        (Self::OnOrAfter, "on_or_after", "is on or after"),
        (Self::IsTrue, "is_true", "is yes"),
        (Self::IsFalse, "is_false", "is no"),
        (Self::Is, "is", "is"),
        (Self::IsNot, "is_not", "is not"),
        (Self::Exists, "exists", "has any"),
        (Self::NotExists, "not_exists", "has none"),
    ];

    fn slug(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(operator, ..)| *operator == self)
            .map_or("", |(_, slug, _)| slug)
    }

    fn parse(slug: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, candidate, _)| *candidate == slug)
            .map(|(operator, ..)| *operator)
    }

    fn takes_value(self) -> bool {
        !matches!(
            self,
            Self::IsEmpty | Self::IsNotEmpty | Self::IsTrue | Self::IsFalse | Self::Exists | Self::NotExists
        )
    }
}

impl FieldKind {
    fn operators(&self) -> &'static [Operator] {
        use Operator::*;
        match self {
            Self::Text => &[
                Contains,
                NotContains,
                Equals,
                NotEquals,
                StartsWith,
                EndsWith,
                IsEmpty,
                IsNotEmpty,
            ],
            Self::Number => &[Equals, NotEquals, Gt, Gte, Lt, Lte, IsEmpty, IsNotEmpty],
            Self::Date => &[On, Before, After, OnOrBefore, OnOrAfter, IsEmpty, IsNotEmpty],
            Self::Boolean => &[IsTrue, IsFalse],
            Self::Select(_) => &[Is, IsNot],
            Self::Exists(_) => &[Exists, NotExists],
        }
    }

    fn input(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Date => "date",
            Self::Boolean => "boolean",
            Self::Select(_) => "select",
            Self::Exists(_) => "exists",
        }
    }
}

impl QueryField {
    fn config(&self) -> Value {
        let operators: Vec<Value> = self
            .kind
            .operators()
            .iter()
            .filter_map(|operator| {
                let (_, slug, label) = Operator::ALL.iter().find(|(candidate, ..)| candidate == operator)?;
                Some(json!({ "value": slug, "label": label, "takesValue": operator.takes_value() }))
            })
            .collect();
        let mut field = json!({
            "name": self.name,
            "label": self.label,
            "type": self.kind.input(),
            "operators": operators,
        });
        if let FieldKind::Select(options) = &self.kind {
            field["options"] = json!(options);
        }
        field
    }
}

/// Keeps the rows that match nested `AND`/`OR` groups of typed constraints the user builds.
///
/// ```ignore
/// table.filter(
///     QueryBuilder::make("query")
///         .text("title")
///         .number("votes")
///         .date("published_at")
///         .boolean("featured")
///         .select("status", [("draft", "Draft"), ("published", "Published")])
///         .many_to_many("tags", Post::tags),
/// )
/// ```
///
/// The request carries the tree as JSON, `{"op":"and","items":[{"field":"title","operator":"contains",
/// "value":"rust"},{"op":"or","items":[..]}]}`. Each constraint is checked against the fields the filter
/// was built with: an unknown field, an operator that is not offered for its type, a value that is not of
/// the type, or a tree deeper than four groups or past forty constraints is dropped. What is left becomes
/// a [`Condition`] of the typed query builder, so values are always bound parameters.
#[derive(Debug, Clone)]
pub struct QueryBuilder(Filter);

impl QueryBuilder {
    pub fn make(name: impl Into<String>) -> Self {
        let name = name.into();
        Self(Filter::of(name.clone(), humanize(&name), FilterKind::Query(Vec::new())))
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.0.label = label.into();
        self
    }

    fn field(mut self, name: &str, kind: FieldKind) -> Self {
        if let FilterKind::Query(fields) = &mut self.0.kind {
            fields.push(QueryField {
                name: name.to_owned(),
                label: humanize(name),
                kind,
                calendar: false,
            });
        }
        self
    }

    /// Text contains, equals, starts with, ends with, or is empty.
    #[must_use]
    pub fn text(self, column: &str) -> Self {
        self.field(column, FieldKind::Text)
    }

    /// Number equals and comparisons.
    #[must_use]
    pub fn number(self, column: &str) -> Self {
        self.field(column, FieldKind::Number)
    }

    /// A timestamp column, compared by its day in the panel's time zone.
    #[must_use]
    pub fn date(self, column: &str) -> Self {
        self.field(column, FieldKind::Date)
    }

    /// A `DATE` column, compared by its stored day in no zone.
    #[must_use]
    pub fn calendar_date(mut self, column: &str) -> Self {
        self = self.field(column, FieldKind::Date);
        if let FilterKind::Query(fields) = &mut self.0.kind
            && let Some(last) = fields.last_mut()
        {
            last.calendar = true;
        }
        self
    }

    #[must_use]
    pub fn boolean(self, column: &str) -> Self {
        self.field(column, FieldKind::Boolean)
    }

    /// One of the `(value, label)` options.
    #[must_use]
    pub fn select<V: Into<Value>, L: Into<String>>(
        self,
        column: &str,
        options: impl IntoIterator<Item = (V, L)>,
    ) -> Self {
        self.field(column, FieldKind::Select(Choice::list(options)))
    }

    /// Whether the row has any related rows of `C`, which point at it through `foreign_key`.
    #[must_use]
    pub fn has_many<C: Model>(self, name: &str, foreign_key: &str) -> Self {
        self.field(
            name,
            FieldKind::Exists(Existence::Children(CountLoader::new::<C>(foreign_key))),
        )
    }

    /// Whether `relation`, such as `Post::tags`, links the row to any related row.
    #[must_use]
    pub fn many_to_many<P: Model, N: Model, F>(self, name: &str, relation: F) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        self.field(name, FieldKind::Exists(Existence::Pivot(Pivot::new(relation))))
    }

    /// Names the last field added.
    #[must_use]
    pub fn labeled(mut self, label: impl Into<String>) -> Self {
        if let FilterKind::Query(fields) = &mut self.0.kind
            && let Some(last) = fields.last_mut()
        {
            last.label = label.into();
        }
        self
    }
}

impl From<QueryBuilder> for Filter {
    fn from(filter: QueryBuilder) -> Self {
        filter.0
    }
}

enum Node {
    Group {
        all: bool,
        items: Vec<Node>,
    },
    Constraint {
        field: usize,
        operator: Operator,
        value: Value,
    },
}

impl Node {
    fn parse(value: &Value, fields: &[QueryField], depth: usize, seen: &mut usize) -> Option<Self> {
        let object = value.as_object()?;
        if let Some(items) = object.get("items") {
            if depth >= MAX_DEPTH {
                return None;
            }
            let all = object.get("op").and_then(Value::as_str) != Some("or");
            let items: Vec<Self> = items
                .as_array()?
                .iter()
                .filter_map(|item| Self::parse(item, fields, depth + 1, seen))
                .collect();
            return (!items.is_empty()).then_some(Self::Group { all, items });
        }
        *seen += 1;
        if *seen > MAX_CONSTRAINTS {
            return None;
        }
        let field = fields
            .iter()
            .position(|field| Some(field.name.as_str()) == object.get("field").and_then(Value::as_str))?;
        let operator = Operator::parse(object.get("operator")?.as_str()?)?;
        let kind = &fields[field].kind;
        if !kind.operators().contains(&operator) {
            return None;
        }
        let value = if operator.takes_value() {
            clean(kind, object.get("value")?)?
        } else {
            Value::Null
        };
        Some(Self::Constraint { field, operator, value })
    }

    fn to_json(&self, fields: &[QueryField]) -> Value {
        match self {
            Self::Group { all, items } => json!({
                "op": if *all { "and" } else { "or" },
                "items": items.iter().map(|item| item.to_json(fields)).collect::<Vec<_>>(),
            }),
            Self::Constraint { field, operator, value } => {
                let mut constraint = Map::new();
                constraint.insert("field".into(), json!(fields[*field].name));
                constraint.insert("operator".into(), json!(operator.slug()));
                if operator.takes_value() {
                    constraint.insert("value".into(), value.clone());
                }
                Value::Object(constraint)
            }
        }
    }

    fn condition<M: Model>(&self, fields: &[QueryField], zone: Option<&TimeZone>) -> Option<Condition> {
        match self {
            Self::Group { all, items } => {
                let conditions: Vec<Condition> = items
                    .iter()
                    .filter_map(|item| item.condition::<M>(fields, zone))
                    .collect();
                match (conditions.is_empty(), all) {
                    (true, _) => None,
                    (false, true) => Some(db::all(conditions)),
                    (false, false) => Some(db::any(conditions)),
                }
            }
            Self::Constraint { field, operator, value } => constraint::<M>(&fields[*field], *operator, value, zone),
        }
    }
}

fn clean(kind: &FieldKind, value: &Value) -> Option<Value> {
    match kind {
        FieldKind::Text => value
            .as_str()
            .filter(|value| !value.is_empty())
            .map(|value| json!(value)),
        FieldKind::Number => match value {
            Value::Number(_) => Some(value.clone()),
            Value::String(text) => text
                .trim()
                .parse::<i64>()
                .map(Value::from)
                .or_else(|_| text.trim().parse::<f64>().ok().map(Value::from).ok_or(()))
                .ok(),
            _ => None,
        },
        FieldKind::Date => value
            .as_str()?
            .parse::<civil::Date>()
            .ok()
            .map(|date| json!(date.to_string())),
        FieldKind::Select(options) => options
            .iter()
            .find(|option| text(&option.value) == text(value))
            .map(|option| option.value.clone()),
        FieldKind::Boolean | FieldKind::Exists(_) => None,
    }
}

fn constraint<M: Model>(
    field: &QueryField,
    operator: Operator,
    value: &Value,
    zone: Option<&TimeZone>,
) -> Option<Condition> {
    use Operator::*;
    if let FieldKind::Exists(existence) = &field.kind {
        let linked = existence.linked::<M>()?;
        return Some(if operator == Exists { linked } else { !linked });
    }
    if !has_column::<M>(&field.name) {
        return None;
    }
    let column = col(&field.name);
    Some(match operator {
        IsEmpty => column.clone().is_null() | column.eq(""),
        IsNotEmpty => column.clone().is_not_null() & column.ne(""),
        IsTrue => column.eq(true),
        IsFalse => column.eq(false),
        _ => {
            let bound = to_db(value);
            match (&field.kind, operator) {
                (FieldKind::Text, Contains) => column.contains(text(value)),
                (FieldKind::Text, NotContains) => !column.contains(text(value)),
                (FieldKind::Text, StartsWith) => column.starts_with(text(value)),
                (FieldKind::Text, EndsWith) => column.ends_with(text(value)),
                (_, Equals | Is) => column.eq(bound),
                (_, NotEquals | IsNot) => column.ne(bound),
                (FieldKind::Number, Gt) => column.gt(bound),
                (FieldKind::Number, Gte) => column.ge(bound),
                (FieldKind::Number, Lt) => column.lt(bound),
                (FieldKind::Number, Lte) => column.le(bound),
                (FieldKind::Date, _) => {
                    let date = text(value).parse::<civil::Date>().ok()?;
                    let zone = if field.calendar { None } else { zone };
                    let (from, to) = match operator {
                        On => (Some(date), Some(date)),
                        Before => return Some(!crate::i18n::timezone::between(&field.name, Some(date), None, zone)),
                        After => return Some(!crate::i18n::timezone::between(&field.name, None, Some(date), zone)),
                        OnOrBefore => (None, Some(date)),
                        OnOrAfter => (Some(date), None),
                        _ => return None,
                    };
                    crate::i18n::timezone::between(&field.name, from, to, zone)
                }
                _ => return None,
            }
        }
    })
}

impl Existence {
    fn linked<M: Model>(&self) -> Option<Condition> {
        let key = format!("{}.{}", M::META.table, M::META.key.name());
        match self {
            Self::Pivot(pivot) => Some(pivot.has_any(&key)),
            Self::Children(children) => children.has_any(&key),
        }
    }
}

/// A table filter. Build one with [`SelectFilter`].
#[derive(Debug, Clone)]
pub struct Filter {
    pub name: String,
    pub label: String,
    pub options: Vec<Choice>,
    pub(super) source: Option<FilterSource>,
    pub(super) kind: FilterKind,
}

/// Where a relationship filter gets its options, and the join table when it filters through one.
#[derive(Debug, Clone)]
pub(super) struct FilterSource {
    pub(super) loader: ChoiceLoader,
    preload: bool,
    pivot: Option<Pivot>,
}

/// A filter's options and applied value for one request.
pub(super) struct ResolvedFilter {
    pub(super) options: Vec<Choice>,
    pub(super) applied: Option<Value>,
    pub(super) options_url: Option<String>,
}

impl Filter {
    pub(crate) fn kind_name(&self) -> &'static str {
        self.kind.name()
    }

    pub(crate) fn kind_config(&self) -> Option<Value> {
        self.config()
    }

    pub(crate) fn related_table(&self) -> Option<&str> {
        self.source.as_ref().map(|source| source.loader.table())
    }

    pub(super) fn of(name: String, label: String, kind: FilterKind) -> Self {
        Self {
            name,
            label,
            options: Vec::new(),
            source: None,
            kind,
        }
    }

    /// The options to show and the requested value if it is one of them.
    ///
    /// A searchable relationship filter loads only the requested row, which also checks that it exists.
    pub(super) async fn resolve(
        &self,
        options_url: Option<&str>,
        requested: Option<&str>,
    ) -> laravel::Result<ResolvedFilter> {
        if let Some(resolved) = self.resolve_typed(requested) {
            return Ok(resolved);
        }
        let among = |options: &[Choice]| {
            options
                .iter()
                .find(|option| Some(text(&option.value).as_str()) == requested)
                .map(|option| option.value.clone())
        };
        match (&self.source, options_url) {
            (None, _) => Ok(ResolvedFilter {
                applied: among(&self.options),
                options: self.options.clone(),
                options_url: None,
            }),
            (Some(source), Some(url)) if !source.preload => {
                let found = match requested {
                    Some(requested) => source.loader.find(&[Value::String(requested.to_owned())]).await?,
                    None => Vec::new(),
                };
                Ok(ResolvedFilter {
                    applied: found.first().map(|option| option.value.clone()),
                    options: found,
                    options_url: Some(format!("{url}/{}", self.name)),
                })
            }
            (Some(source), _) => {
                let options = source.loader.all().await?;
                Ok(ResolvedFilter {
                    applied: among(&options),
                    options,
                    options_url: None,
                })
            }
        }
    }

    /// Narrows the query to the rows that have `value`, a key of the filter's options.
    pub(super) fn apply<M: Model>(&self, query: db::Builder<M>, value: &Value) -> db::Builder<M> {
        if !matches!(self.kind, FilterKind::Select) {
            return self.apply_typed(query, value);
        }
        match self.source.as_ref().and_then(|source| source.pivot.as_ref()) {
            Some(pivot) => {
                assert!(
                    pivot.parent_type() == TypeId::of::<M>(),
                    "the filter `{}` is a relationship of a different model than the table loads",
                    self.name
                );
                query.filter(pivot.parents_with(&qualified::<M>(M::META.key.name()), vec![to_db(value)]))
            }
            None if has_column::<M>(&self.name) => query.filter(col(&self.name).eq(to_db(value))),
            None => query,
        }
    }
}

/// A dropdown filter: `WHERE column = value`.
#[derive(Debug, Clone)]
pub struct SelectFilter(Filter);

impl SelectFilter {
    pub fn make(name: impl Into<String>) -> Self {
        let name = name.into();
        Self(Filter::of(name.clone(), humanize(&name), FilterKind::Select))
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.0.label = label.into();
        self
    }

    /// Static `(value, label)` options; an applied value binds as the option's original JSON value.
    #[must_use]
    pub fn options<V: Into<Value>, L: Into<String>>(mut self, options: impl IntoIterator<Item = (V, L)>) -> Self {
        self.0.options = Choice::list(options);
        self
    }

    /// Offers the rows of `P` as `(key, label_column)`, searched on the server as the user types.
    ///
    /// The page carries only the applied row's label. Needs [`Table::filter_options_url`], or loads every
    /// row like [`preload`](Self::preload).
    #[must_use]
    pub fn relationship<P: Model + Serialize>(mut self, label_column: &str) -> Self {
        self.0.source = Some(FilterSource {
            loader: ChoiceLoader::new::<P>(label_column),
            preload: false,
            pivot: None,
        });
        self
    }

    /// Keeps the rows that `relation`, such as `Post::tags`, links to the chosen row of the related model,
    /// offered as `label_column` and searched like [`relationship`](Self::relationship).
    #[must_use]
    pub fn many_to_many<P: Model, N: Model, F>(mut self, relation: F, label_column: &str) -> Self
    where
        F: Fn(&P) -> ManyToMany<P, N> + Copy + Send + Sync + 'static,
        N::Key: IntoKeys<N>,
    {
        self.0.source = Some(FilterSource {
            loader: ChoiceLoader::new::<N>(label_column),
            preload: false,
            pivot: Some(Pivot::new(relation)),
        });
        self
    }

    /// Loads every row of the relationship's model into the page, for a table small enough to list.
    #[must_use]
    pub fn preload(mut self) -> Self {
        if let Some(source) = &mut self.0.source {
            source.preload = true;
        }
        self
    }
}

impl From<SelectFilter> for Filter {
    fn from(filter: SelectFilter) -> Self {
        filter.0
    }
}
