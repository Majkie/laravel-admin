use std::collections::HashMap;

use laravel::db::Condition;
use laravel::http::Request;
use laravel::time::civil;
use serde::Serialize;
use serde_json::{Value, json};

use crate::support::text::humanize;
use crate::table::filters::{self, DatePreset};

fn query(request: &Request) -> HashMap<String, String> {
    form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect()
}

/// A range of days from a dashboard date filter; either side may be open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub from: Option<civil::Date>,
    pub to: Option<civil::Date>,
}

impl Period {
    /// A condition on a timestamp column, compared by its day in the panel's time zone. Without a zone it
    /// compares the stored UTC day.
    pub fn condition(&self, column: &str) -> Condition {
        crate::i18n::timezone::between(
            column,
            self.from,
            self.to,
            crate::i18n::timezone::resolve(None).as_ref(),
        )
    }

    /// A condition on a `DATE` column, compared by its stored day in no zone.
    pub fn calendar_condition(&self, column: &str) -> Condition {
        crate::i18n::timezone::between(column, self.from, self.to, None)
    }

    /// The days in the period, when both ends are set.
    pub fn days(&self) -> Option<i64> {
        let (from, to) = (self.from?, self.to?);
        Some((to - from).get_days() as i64 + 1)
    }
}

/// A dropdown on a single widget, such as a chart's "Last 30 days".
///
/// ```ignore
/// let range = WidgetFilter::select(&request, "posts_range", [("7", "Last 7 days"), ("30", "Last 30 days")]).default("30");
/// let days: i64 = range.value().parse().unwrap_or(30);
/// Chart::line("Posts").filter(range)
/// ```
///
/// The choice lives in the query string as `{key}_filter`; a value that is not one of the options falls back to
/// the default, and only the widget's own data reloads when it changes.
#[derive(Debug, Clone, Serialize)]
pub struct WidgetFilter {
    pub(crate) param: String,
    pub(crate) options: Vec<WidgetFilterOption>,
    pub(crate) value: String,
    #[serde(skip)]
    requested: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WidgetFilterOption {
    pub value: String,
    pub label: String,
}

impl WidgetFilter {
    /// The first option is the default until [`default`](Self::default) says otherwise.
    pub fn select<V: Into<String>, L: Into<String>>(
        request: &Request,
        key: impl Into<String>,
        options: impl IntoIterator<Item = (V, L)>,
    ) -> Self {
        let param = format!("{}_filter", key.into());
        let options: Vec<_> = options
            .into_iter()
            .map(|(value, label)| WidgetFilterOption {
                value: value.into(),
                label: label.into(),
            })
            .collect();
        let requested = query(request).remove(&param);
        let mut filter = Self {
            param,
            value: String::new(),
            options,
            requested,
        };
        filter.value = filter.pick(None);
        filter
    }

    #[must_use]
    pub fn default(mut self, value: impl Into<String>) -> Self {
        let fallback = value.into();
        self.value = self.pick(Some(&fallback));
        self
    }

    /// The chosen option's value.
    pub fn value(&self) -> &str {
        &self.value
    }

    fn pick(&self, fallback: Option<&str>) -> String {
        let has = |value: &str| self.options.iter().any(|option| option.value == value);
        self.requested
            .as_deref()
            .filter(|value| has(value))
            .or(fallback.filter(|value| has(value)))
            .or(self.options.first().map(|option| option.value.as_str()))
            .unwrap_or_default()
            .to_owned()
    }
}

/// The values of a dashboard's filters for one request, by filter name.
#[derive(Debug, Clone, Default)]
pub struct FilterValues(HashMap<String, String>);

impl FilterValues {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }
}

#[derive(Debug, Clone)]
enum Kind {
    Select(Vec<(String, String)>),
    DateRange(Vec<DatePreset>),
}

/// One control of the dashboard's filter bar.
#[derive(Debug, Clone)]
pub struct DashboardFilter {
    name: String,
    label: String,
    kind: Kind,
    default: Option<String>,
}

impl DashboardFilter {
    /// A dropdown; read the choice with [`WidgetScope::filter`](super::WidgetScope::filter).
    pub fn select<V: Into<String>, L: Into<String>>(
        name: impl Into<String>,
        options: impl IntoIterator<Item = (V, L)>,
    ) -> Self {
        let name = name.into();
        Self {
            label: humanize(&name),
            name,
            kind: Kind::Select(
                options
                    .into_iter()
                    .map(|(value, label)| (value.into(), label.into()))
                    .collect(),
            ),
            default: None,
        }
    }

    /// A preset or custom range of days; read it with [`WidgetScope::period`](super::WidgetScope::period).
    pub fn date_range(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            label: humanize(&name),
            name,
            kind: Kind::DateRange(filters::all_presets()),
            default: None,
        }
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Applies until the user picks something else; a select takes its option value.
    #[must_use]
    pub fn default(mut self, value: impl Into<String>) -> Self {
        self.default = Some(value.into());
        self
    }

    /// The preset a date range starts on.
    #[must_use]
    pub fn default_preset(self, preset: DatePreset) -> Self {
        self.default(filters::preset_slug(preset))
    }

    /// Offers these date shortcuts, in this order.
    #[must_use]
    pub fn presets(mut self, presets: impl IntoIterator<Item = DatePreset>) -> Self {
        if let Kind::DateRange(current) = &mut self.kind {
            *current = presets.into_iter().collect();
        }
        self
    }

    fn accepts(&self, value: &str) -> bool {
        match &self.kind {
            Kind::Select(options) => options.iter().any(|(option, _)| option == value),
            Kind::DateRange(presets) => filters::parse_range(value, presets).is_some(),
        }
    }

    fn value(&self, query: &HashMap<String, String>) -> Option<String> {
        match query.get(&format!("filters[{}]", self.name)) {
            Some(value) if value.is_empty() => None,
            Some(value) if self.accepts(value) => Some(value.clone()),
            _ => self.default.clone().filter(|value| self.accepts(value)),
        }
    }

    fn config(&self, value: Option<&String>) -> Value {
        let (kind, options, presets) = match &self.kind {
            Kind::Select(options) => (
                "select",
                options
                    .iter()
                    .map(|(value, label)| json!({ "value": value, "label": label }))
                    .collect(),
                Vec::new(),
            ),
            Kind::DateRange(presets) => (
                "date_range",
                Vec::new(),
                presets
                    .iter()
                    .map(|preset| json!({ "value": filters::preset_slug(*preset), "label": filters::preset_label(*preset) }))
                    .collect(),
            ),
        };
        json!({
            "name": self.name,
            "label": self.label,
            "type": kind,
            "options": options,
            "config": { "presets": presets },
            "value": value,
            "searchable": false,
            "optionsUrl": null,
        })
    }
}

/// The dashboard's filter bar, set with `panel.dashboard_filters(|filters| ..)`.
///
/// ```ignore
/// panel.dashboard_filters(|filters| {
///     filters
///         .filter(DashboardFilter::date_range("period").default_preset(DatePreset::Last30Days))
///         .filter(DashboardFilter::select("status", [("draft", "Draft"), ("published", "Published")]))
/// })
/// ```
///
/// Values travel in the URL (`?filters[period]=last_7_days`) and reach every widget through [`WidgetScope`](super::WidgetScope).
#[derive(Debug, Clone, Default)]
pub struct DashboardFilters(Vec<DashboardFilter>);

impl DashboardFilters {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn filter(mut self, filter: DashboardFilter) -> Self {
        self.0.push(filter);
        self
    }

    pub(crate) fn resolve(&self, request: &Request) -> (FilterValues, Value) {
        let query = query(request);
        let values: HashMap<String, String> = self
            .0
            .iter()
            .filter_map(|filter| filter.value(&query).map(|value| (filter.name.clone(), value)))
            .collect();
        let config = self
            .0
            .iter()
            .map(|filter| filter.config(values.get(&filter.name)))
            .collect();
        (FilterValues(values), Value::Array(config))
    }
}

impl DashboardFilters {
    pub(crate) fn listing(&self) -> Vec<Value> {
        self.0
            .iter()
            .map(|filter| {
                let config = filter.config(None);
                let options = match &filter.kind {
                    Kind::Select(_) => config["options"].clone(),
                    Kind::DateRange(_) => config["config"]["presets"].clone(),
                };
                json!({
                    "name": config["name"],
                    "label": config["label"],
                    "type": config["type"],
                    "options": options,
                })
            })
            .collect()
    }
}

pub(crate) fn period(value: &str) -> Option<Period> {
    let (from, to) = filters::parse_range(value, &filters::all_presets())?;
    Some(Period { from, to })
}
