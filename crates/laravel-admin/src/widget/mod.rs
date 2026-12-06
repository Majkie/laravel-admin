//! Dashboard widgets: [`Widget`], the built-in [`Stat`], [`Chart`], and [`TableWidget`], and [`Widgets`].
//!
//! Widgets work on their own in any Inertia handler: put a `Vec<Widget>` in the page props and render
//! it with `<Widgets widgets={..} />`, or wrap the async code that builds them in [`Widgets`] to send
//! them as a deferred prop.

use std::fmt;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use laravel::axum::body::Body;
use laravel::axum::http;
use laravel::db;
use laravel::http::Request;
use laravel::inertia::{self, Prop};
use laravel::model::Model;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::resource::BoxFuture;
use crate::table::{Table, TableData, equals_condition};

mod filter;
mod lazy;

pub use filter::{DashboardFilter, DashboardFilters, FilterValues, Period, WidgetFilter, WidgetFilterOption};
pub use lazy::LazyWidget;

/// The number of grid columns a widget can span.
const GRID_COLUMNS: u8 = 12;

/// A dashboard widget, serialized as `{ type, name, columnSpan, props }`.
///
/// Build custom widget types with `Widget::custom("revenue").prop("amount", 120)` and register a
/// component for the type in the frontend's `widgets` registry.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub column_span: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_span_md: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_span_sm: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poll: Option<u64>,
    #[serde(skip)]
    pub sort: i32,
    #[serde(skip)]
    pub visible: bool,
    pub props: Map<String, Value>,
}

impl Widget {
    pub(crate) fn translated(mut self) -> Self {
        let mut props = Value::Object(std::mem::take(&mut self.props));
        crate::i18n::lang::localize(&mut props);
        if let Value::Object(props) = props {
            self.props = props;
        }
        self
    }

    /// A widget rendered by the frontend component registered for `kind`.
    pub fn new(kind: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            name: name.into(),
            column_span: 6,
            column_span_md: None,
            column_span_sm: None,
            poll: None,
            sort: 0,
            visible: true,
            props: Map::new(),
        }
    }

    /// A custom widget whose name is its type; use [`name`](Self::name) when a page has several.
    pub fn custom(kind: impl Into<String>) -> Self {
        let kind = kind.into();
        Self::new(kind.clone(), kind)
    }

    /// Identifies the widget on the page, and prefixes a table widget's query parameters.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// How many of the 12 grid columns the widget spans on large screens, from 1 to 12.
    #[must_use]
    pub fn column_span(mut self, span: u8) -> Self {
        self.column_span = span.clamp(1, GRID_COLUMNS);
        self
    }

    /// The columns the widget spans from the `md` breakpoint; defaults to the `sm` span.
    #[must_use]
    pub fn column_span_md(mut self, span: u8) -> Self {
        self.column_span_md = Some(span.clamp(1, GRID_COLUMNS));
        self
    }

    /// The columns the widget spans from the `sm` breakpoint (half a row by default, a full row for spans of 6 or more); phones always get the full width.
    #[must_use]
    pub fn column_span_sm(mut self, span: u8) -> Self {
        self.column_span_sm = Some(span.clamp(1, GRID_COLUMNS));
        self
    }

    /// Lower numbers come first; widgets with the same number keep the order they were built in.
    #[must_use]
    pub fn sort(mut self, sort: i32) -> Self {
        self.sort = sort;
        self
    }

    /// Leaves the widget out when false, for example `.visible(user.is_admin)`.
    #[must_use]
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Reloads the widget (and the widgets that load with it) on this interval while the tab is visible.
    #[must_use]
    pub fn poll(mut self, interval: Duration) -> Self {
        self.poll = Some(interval.as_secs().max(1));
        self
    }

    /// Sets a component-specific prop, sent to the frontend as `props[key]`.
    #[must_use]
    pub fn prop(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.props.insert(key.into(), value.into());
        self
    }
}

macro_rules! widget_methods {
    () => {
        #[must_use]
        pub fn name(self, name: impl Into<String>) -> Self {
            Self(self.0.name(name))
        }

        /// The columns spanned from the `lg` breakpoint, from 1 to 12.
        #[must_use]
        pub fn column_span(self, span: u8) -> Self {
            Self(self.0.column_span(span))
        }

        #[must_use]
        pub fn column_span_md(self, span: u8) -> Self {
            Self(self.0.column_span_md(span))
        }

        #[must_use]
        pub fn column_span_sm(self, span: u8) -> Self {
            Self(self.0.column_span_sm(span))
        }

        /// Lower numbers come first.
        #[must_use]
        pub fn sort(self, sort: i32) -> Self {
            Self(self.0.sort(sort))
        }

        /// Leaves the widget out when false.
        #[must_use]
        pub fn visible(self, visible: bool) -> Self {
            Self(self.0.visible(visible))
        }

        /// Reloads the widget on this interval while the tab is visible.
        #[must_use]
        pub fn poll(self, interval: Duration) -> Self {
            Self(self.0.poll(interval))
        }
    };
}

/// A number a widget can plot, kept as an integer when it is one.
pub trait Number {
    fn into_value(self) -> Value;
}

macro_rules! numbers {
    ($($number:ty),*) => {
        $(impl Number for $number {
            fn into_value(self) -> Value {
                Value::from(self)
            }
        })*
    };
}

numbers!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64);

fn numbers<N: Number>(values: impl IntoIterator<Item = N>) -> Vec<Value> {
    values.into_iter().map(Number::into_value).collect()
}

/// "Latest posts" becomes "latest_posts".
fn slug(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            slug.extend(c.to_lowercase());
        } else if !slug.ends_with('_') {
            slug.push('_');
        }
    }
    slug.trim_matches('_').to_owned()
}

/// Which way a [`Stat`] has moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trend {
    Up,
    Down,
    Flat,
}

impl Trend {
    fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Flat => "flat",
        }
    }
}

/// A single number with a label, an optional trend, and an optional sparkline.
#[derive(Debug, Clone)]
pub struct Stat(Widget);

impl Stat {
    /// `value` may be a number or preformatted text such as `"12.4k"`.
    pub fn make(label: impl Into<String>, value: impl Into<Value>) -> Self {
        let label = label.into();
        let name = slug(&label);
        Self(
            Widget::new("stat", name)
                .column_span(3)
                .prop("label", label)
                .prop("value", value),
        )
    }

    /// A line of context under the value, such as "12% more than last week".
    #[must_use]
    pub fn description(self, description: impl Into<String>) -> Self {
        Self(self.0.prop("description", description.into()))
    }

    /// The direction of the change; colors default to green for up and red for down.
    #[must_use]
    pub fn trend(self, trend: Trend) -> Self {
        Self(self.0.prop("trend", trend.as_str()))
    }

    /// Overrides the color: `gray`, `green`, `yellow`, `red`, or `blue`.
    #[must_use]
    pub fn color(self, color: impl Into<String>) -> Self {
        Self(self.0.prop("color", color.into()))
    }

    /// A small line chart of recent values, drawn behind the stat.
    #[must_use]
    pub fn series<N: Number>(self, series: impl IntoIterator<Item = N>) -> Self {
        Self(self.0.prop("series", numbers(series)))
    }

    widget_methods!();
}

impl From<Stat> for Widget {
    fn from(stat: Stat) -> Self {
        stat.0
    }
}

/// One named series of a [`Chart`], with a value for each label.
#[derive(Debug, Clone, Serialize)]
pub struct Dataset {
    pub label: String,
    pub data: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

impl Dataset {
    pub fn make<N: Number>(label: impl Into<String>, data: impl IntoIterator<Item = N>) -> Self {
        Self {
            label: label.into(),
            data: numbers(data),
            color: None,
        }
    }

    /// `accent`, `blue`, `green`, `yellow`, `red`, or `gray`. Datasets default to a rotating palette.
    #[must_use]
    pub fn color(mut self, color: impl Into<String>) -> Self {
        self.color = Some(color.into());
        self
    }
}

/// A line, area, bar, pie or doughnut chart of one or more datasets over shared labels.
#[derive(Debug, Clone)]
pub struct Chart(Widget);

impl Chart {
    pub fn line(heading: impl Into<String>) -> Self {
        Self::new("line", heading)
    }

    pub fn bar(heading: impl Into<String>) -> Self {
        Self::new("bar", heading)
    }

    /// A line with the area under it filled.
    pub fn area(heading: impl Into<String>) -> Self {
        Self::new("area", heading)
    }

    /// Slices of the first dataset, one per label.
    pub fn pie(heading: impl Into<String>) -> Self {
        Self::new("pie", heading)
    }

    /// A pie with a hole that shows the total.
    pub fn doughnut(heading: impl Into<String>) -> Self {
        Self::new("doughnut", heading)
    }

    fn new(kind: &str, heading: impl Into<String>) -> Self {
        let heading = heading.into();
        Self(
            Widget::new("chart", slug(&heading))
                .prop("kind", kind)
                .prop("heading", heading)
                .prop("labels", Vec::<Value>::new())
                .prop("datasets", Vec::<Value>::new()),
        )
    }

    #[must_use]
    pub fn description(self, description: impl Into<String>) -> Self {
        Self(self.0.prop("description", description.into()))
    }

    /// The category of each value, such as the days of the week.
    #[must_use]
    pub fn labels<L: Into<String>>(self, labels: impl IntoIterator<Item = L>) -> Self {
        let labels: Vec<String> = labels.into_iter().map(Into::into).collect();
        Self(self.0.prop("labels", labels))
    }

    /// Adds a dataset with a default color.
    #[must_use]
    pub fn dataset<N: Number>(self, label: impl Into<String>, data: impl IntoIterator<Item = N>) -> Self {
        self.with_dataset(Dataset::make(label, data))
    }

    /// Adds a dataset built with [`Dataset::make`], for example to set its color.
    #[must_use]
    pub fn with_dataset(mut self, dataset: Dataset) -> Self {
        let mut datasets = match self.0.props.remove("datasets") {
            Some(Value::Array(datasets)) => datasets,
            _ => Vec::new(),
        };
        datasets.push(serde_json::to_value(dataset).unwrap_or_default());
        Self(self.0.prop("datasets", datasets))
    }

    /// A dropdown in the chart's header; build the data from [`WidgetFilter::value`].
    #[must_use]
    pub fn filter(self, filter: WidgetFilter) -> Self {
        Self(self.0.prop("filter", serde_json::to_value(filter).unwrap_or_default()))
    }

    /// Stacks the datasets on top of each other instead of side by side (bars, areas, lines).
    #[must_use]
    pub fn stacked(self) -> Self {
        Self(self.0.prop("stacked", true))
    }

    /// The plot's height in pixels; 240 by default.
    #[must_use]
    pub fn height(self, pixels: u16) -> Self {
        Self(self.0.prop("height", pixels))
    }

    /// Text shown instead of the plot when there is nothing to draw.
    #[must_use]
    pub fn empty(self, message: impl Into<String>) -> Self {
        Self(self.0.prop("empty", message.into()))
    }

    widget_methods!();
}

impl From<Chart> for Widget {
    fn from(chart: Chart) -> Self {
        chart.0
    }
}

/// A [`Table`] shown on a dashboard, with its own query parameters.
#[derive(Debug, Clone)]
pub struct TableWidget(Widget);

impl TableWidget {
    /// Loads `table` for the request and names its query parameters after the heading
    /// (`latest_posts_sort`, `latest_posts_page`, ..) so it can share a page with other tables.
    pub async fn load<M: Model + Serialize>(
        heading: impl Into<String>,
        table: Table,
        request: &Request,
    ) -> laravel::Result<Self> {
        let heading = heading.into();
        let data = table.name(slug(&heading)).load::<M>(request).await?;
        Ok(Self::make(heading, data))
    }

    /// Wraps a table that was loaded with its own [`Table::name`].
    pub fn make(heading: impl Into<String>, table: TableData) -> Self {
        let heading = heading.into();
        let name = table
            .params
            .page
            .strip_suffix("_page")
            .map_or_else(|| slug(&heading), str::to_owned);
        Self(
            Widget::new("table", name)
                .column_span(12)
                .prop("heading", heading)
                .prop("table", serde_json::to_value(table).unwrap_or_default()),
        )
    }

    widget_methods!();
}

impl From<TableWidget> for Widget {
    fn from(table: TableWidget) -> Self {
        table.0
    }
}

type Loader = Arc<dyn Fn(Request, WidgetScope) -> BoxFuture<'static, laravel::Result<Vec<Widget>>> + Send + Sync>;

/// The rows a resource's widgets cover: all of them, or on a nested index
/// (`/admin/authors/{author}/posts`) only the parent's.
///
/// Build the widgets' queries from [`query`](Self::query) instead of `Model::query()` and a nested
/// page counts only its own rows.
#[derive(Debug, Clone, Default)]
pub struct WidgetScope {
    equals: Option<(String, Value)>,
    filters: FilterValues,
}

impl WidgetScope {
    pub(crate) fn equals(foreign_key: String, value: Value) -> Self {
        Self {
            equals: Some((foreign_key, value)),
            filters: FilterValues::default(),
        }
    }

    pub(crate) fn with_filters(mut self, filters: FilterValues) -> Self {
        self.filters = filters;
        self
    }

    /// The value of a dashboard filter (`panel.dashboard_filters(..)`): a select's option or a date range's text.
    pub fn filter(&self, name: &str) -> Option<&str> {
        self.filters.get(name)
    }

    /// The days chosen in a dashboard date range filter.
    pub fn period(&self, name: &str) -> Option<Period> {
        self.filter(name).and_then(filter::period)
    }

    /// The query of `M` limited to the rows the page covers, for a stat's count or a chart's series.
    ///
    /// `M` must be the model of the resource the widgets belong to.
    pub fn query<M: Model>(&self) -> db::Builder<M> {
        let query = crate::tenancy::query::<M>();
        match &self.equals {
            Some((column, value)) => query.filter(equals_condition::<M>(column, value)),
            None => query,
        }
    }

    /// Whether the page covers only some of the rows, such as one author's posts.
    pub fn is_scoped(&self) -> bool {
        self.equals.is_some()
    }
}

/// The async code that builds a page's widgets, from queries to charts.
///
/// ```ignore
/// Widgets::new(|request| async move {
///     Ok(vec![Stat::make("Posts", Post::query().count().await?).into()])
/// })
/// ```
///
/// Widgets of a resource also show above its nested indexes, such as an author's posts. Widgets from
/// [`new`](Self::new) cannot tell which rows a page covers, so they are left out of nested pages
/// instead of showing numbers for every parent. Build them with [`scoped`](Self::scoped) to show them there too.
#[derive(Clone)]
pub struct Widgets {
    load: Loader,
    scoped: bool,
}

impl fmt::Debug for Widgets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Widgets")
    }
}

impl Widgets {
    /// `load` receives an owned copy of the request (method, URL, and headers), so it can read the
    /// query string, for example to load a [`TableWidget`].
    ///
    /// These widgets cover every row of the resource, so a nested index does not show them. Use
    /// [`scoped`](Self::scoped) for widgets that follow the parent record.
    pub fn new<F, Fut>(load: F) -> Self
    where
        F: Fn(Request) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Vec<Widget>>> + Send + 'static,
    {
        Self {
            load: Arc::new(move |request, _| Box::pin(load(request))),
            scoped: false,
        }
    }

    /// Like [`new`](Self::new), for widgets that count the rows of the page: `scope` limits
    /// [`WidgetScope::query`] to the parent's rows on a nested index and covers every row elsewhere.
    ///
    /// ```ignore
    /// Widgets::scoped(|_, scope| async move {
    ///     let drafts = scope.query::<Post>().filter(Post::status.eq("draft")).count().await?;
    ///     Ok(vec![Stat::make("Drafts", drafts).into()])
    /// })
    /// ```
    pub fn scoped<F, Fut>(load: F) -> Self
    where
        F: Fn(Request, WidgetScope) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Vec<Widget>>> + Send + 'static,
    {
        Self {
            load: Arc::new(move |request, scope| Box::pin(load(request, scope))),
            scoped: true,
        }
    }

    /// Builds the widgets now, to put them straight into the page props.
    pub async fn load(&self, request: &Request) -> laravel::Result<Vec<Widget>> {
        (self.load)(replay(request), WidgetScope::default()).await.map(arrange)
    }

    /// A deferred Inertia prop: the page renders first and the client fetches the widgets right after.
    ///
    /// Render it with `<DeferredWidgets data="widgets" widgets={widgets} />`.
    pub fn defer(&self, request: &Request) -> Prop {
        self.defer_in(request, WidgetScope::default())
    }

    /// The deferred prop of a page that covers `scope`'s rows, or none when the widgets cannot be scoped.
    pub(crate) fn defer_for(&self, request: &Request, scope: Option<(String, Value)>) -> Option<Prop> {
        match scope {
            None => Some(self.defer(request)),
            Some((foreign_key, value)) if self.scoped => {
                Some(self.defer_in(request, WidgetScope::equals(foreign_key, value)))
            }
            Some(_) => None,
        }
    }

    pub(crate) fn defer_in(&self, request: &Request, scope: WidgetScope) -> Prop {
        let widgets = loaded(self.load.clone(), replay(request), scope);
        inertia::defer(async move || Ok::<_, laravel::Error>(widgets.await))
    }

    pub(crate) async fn load_in(&self, request: &Request, scope: WidgetScope) -> Vec<Widget> {
        loaded(self.load.clone(), replay(request), scope).await
    }
}

async fn loaded(loader: Loader, request: Request, scope: WidgetScope) -> Vec<Widget> {
    match loader(request, scope).await {
        Ok(widgets) => arrange(widgets),
        Err(error) => vec![error_widget("widgets", &error)],
    }
}

/// An owned copy of the request's method, URL, and headers for code that outlives the handler.
pub(crate) fn replay(request: &Request) -> Request {
    let mut copy = http::Request::new(Body::empty());
    *copy.method_mut() = http::Method::GET;
    *copy.uri_mut() = request.uri().clone();
    *copy.headers_mut() = request.headers().clone();
    let mut copy = Request::from_http(copy);
    crate::tenancy::carry(request, &mut copy);
    copy
}

fn arrange(mut widgets: Vec<Widget>) -> Vec<Widget> {
    widgets.retain(|widget| widget.visible);
    widgets.sort_by_key(|widget| widget.sort);
    widgets.into_iter().map(Widget::translated).collect()
}

fn error_widget(name: &str, error: &laravel::Error) -> Widget {
    tracing::error!(widget = name, %error, "Widget failed to load");
    Widget::new("widget-error", name)
        .column_span(12)
        .prop("message", crate::i18n::lang::trans("widgets.failed"))
}
