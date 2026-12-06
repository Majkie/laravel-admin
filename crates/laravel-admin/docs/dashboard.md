# Dashboard and widgets

The panel's dashboard (`{path}`) and the top of a resource's index page show widgets: stats, charts and tables on a 12-column grid.

```rust
use laravel_admin::{Chart, Stat, Trend};

panel.widgets(|request| async move {
    let posts = Post::query().count().await?;
    Ok(vec![
        Stat::make("Posts", posts).description("Written so far").trend(Trend::Up).into(),
        Chart::bar("Posts per status")
            .labels(["Draft", "Published"])
            .dataset("Posts", [3_u64, 5])
            .column_span(6)
            .into(),
    ])
})
```

The widgets load as a deferred Inertia prop: the page renders with a skeleton and the client fetches them right after, so a slow query never blocks the page.

## Registering widgets

| Where | Method | Closure |
| --- | --- | --- |
| Dashboard, as a batch | `Panel::widgets(\|request\| ..)` | returns `Vec<Widget>` |
| Dashboard, as a batch that reads filters | `Panel::scoped_widgets(\|request, scope\| ..)` | returns `Vec<Widget>` |
| Dashboard, one request each | `Panel::widget(LazyWidget)` | returns one `Widget` |
| A resource's index (and nested indexes) | `Resource::widgets() -> Option<Widgets>` | `Widgets::new(\|request\| ..)` or `Widgets::scoped(\|request, scope\| ..)` |

Batch widgets are loaded in one deferred request, so the page waits for the slowest of them (run their queries in parallel with `laravel::task::try_join!`). A `LazyWidget` is a separate deferred prop: it loads on its own, can fail alone (its slot shows an error card), and a slow one never holds up the others.

## Widgets

| Widget | Methods |
| --- | --- |
| `Stat::make(label, value)` | `description(text)`, `trend(Trend::Up \| Down \| Flat)`, `color(name)`, `series(values)` for a sparkline. The value is a number or preformatted text like `"12.4k"`. |
| `Chart::line \| bar \| area \| pie \| doughnut(heading)` | `description`, `labels([..])`, `dataset(label, values)`, `with_dataset(Dataset)`, `filter(WidgetFilter)`, `stacked()`, `height(px)` (default 240), `empty(text)` |
| `Dataset::make(label, values)` | `color("accent" \| "blue" \| "green" \| "yellow" \| "red" \| "gray")` |
| `TableWidget::load::<Model>(heading, table, &request).await?` | A [`Table`](tables.md) on the dashboard. It names its parameters after the heading (`latest_posts_page`, ...), so paging and sorting reload only that widget. |
| `Widget::custom(kind)`, `Widget::new(kind, name)` | Your own widget; `prop(key, value)` and register the component with `widgets.register(kind, Component)` on the frontend. |

Every widget (convert with `.into()`) has `name(text)`, `column_span(n)`, `column_span_md(n)`, `column_span_sm(n)`, `sort(n)`, `visible(bool)` and `poll(Duration)`.

| Span | Applies |
| --- | --- |
| `column_span(1..=12)` | Large screens. |
| `column_span_md(n)` | From the `md` breakpoint; defaults to the `sm` span. |
| `column_span_sm(n)` | From the `sm` breakpoint; half a row by default, a full row for spans of 6 or more. Phones always get the full width. |

```rust
Chart::area("Posts over time")
    .labels(labels)
    .dataset("Posts", per_day)
    .column_span(8)
    .column_span_md(12)
```

Widgets are ordered by `sort` (lower first), then by the order they were built.

## Lazy widgets

```rust
LazyWidget::make("status_mix", |_request, scope| async move {
    let by_status = posts_by_status(&scope).await?;
    let (labels, totals): (Vec<_>, Vec<_>) = by_status.into_iter().unzip();
    Ok(Chart::doughnut("Status mix")
        .labels(labels)
        .dataset("Posts", totals)
        .poll(Duration::from_secs(30))
        .into())
})
.column_span(4)
.column_span_md(6)
.sort(10)
```

`LazyWidget::make(name, closure)` needs a unique name. The page ships a placeholder of the widget's size; the spans set on the `LazyWidget` win over the ones on the returned widget. `visible_when(|request| async move { is_admin })` leaves the widget out without running its query (the closure returns a plain `bool`). `laravel make:admin-widget Revenue` writes one.

## Polling

`poll(Duration)` reloads the widget (and the widgets that load with it) on that interval while the browser tab is visible. Put it on the widget that needs it; a batch of widgets from one closure reloads together.

## Dashboard filters

A filter bar above the widgets. Its values live in the URL (`?filters[period]=last_7_days`) and reach every widget through `WidgetScope`; changing one reloads only the widgets.

```rust
use laravel_admin::{DashboardFilter, DatePreset};

panel
    .dashboard_filters(|filters| {
        filters
            .filter(
                DashboardFilter::date_range("period")
                    .label("Created")
                    .presets([DatePreset::Last7Days, DatePreset::Last30Days, DatePreset::ThisYear])
                    .default_preset(DatePreset::ThisYear),
            )
            .filter(DashboardFilter::select("status", [("draft", "Draft"), ("published", "Published")]).label("Status"))
    })
    .scoped_widgets(|request, scope| async move {
        let posts = tenancy::query::<Post>();
        let posts = match scope.period("period") {
            Some(period) => posts.filter(period.condition("created_at")),
            None => posts,
        };
        let posts = match scope.filter("status") {
            Some(status) => posts.filter(Post::status.eq(status)),
            None => posts,
        };
        Ok(vec![Stat::make("Posts", posts.count().await?).into()])
    })
```

| Item | Purpose |
| --- | --- |
| `DashboardFilter::select(name, options)` | A dropdown. Read with `scope.filter(name) -> Option<&str>`. |
| `DashboardFilter::date_range(name)` | Presets or a custom range. Read with `scope.period(name) -> Option<Period>`; presets and `Period::condition` use the panel's time zone (`Period::calendar_condition` for a `DATE` column). |
| `.label(text)`, `.default(value)`, `.default_preset(DatePreset)`, `.presets([..])` | Presentation and defaults. |
| `Period::condition(column)` | A condition on a date or timestamp column, compared by its day. |
| `Period::days()` | The length in days when both ends are set. |

`scoped_widgets` and `LazyWidget` closures receive the `WidgetScope`; `Panel::widgets` does not, so it cannot read the filters.

## Per-widget filters

A dropdown inside one chart's header that reloads only that widget's data:

```rust
let range = WidgetFilter::select(&request, "posts_over_time", [("7", "Last 7 days"), ("30", "Last 30 days")])
    .default("30");
let days: i64 = range.value().parse().unwrap_or(30);
Chart::area("Posts over time").labels(labels).dataset("Posts", series).filter(range)
```

The choice lives in the query string as `{key}_filter`. A value that is not one of the options falls back to the default. The first option is the default until `default(value)` says otherwise. Give each widget filter its own key.

## Widgets on resource pages

```rust
fn widgets() -> Option<Widgets> {
    Some(Widgets::scoped(|_, scope| async move {
        let drafts = scope.query::<Post>().filter(Post::status.eq("draft")).count().await?;
        Ok(vec![Stat::make("Drafts", drafts).color("yellow").into()])
    }))
}
```

Widgets of a resource also show above its nested indexes (for example an author's posts). `Widgets::new` widgets cover every row, so a nested index leaves them out; `Widgets::scoped` widgets use `scope.query::<M>()` (with `M` the resource's model), which narrows to the parent's rows when nested and to the tenant when the panel has tenancy. `scope.is_scoped()` tells whether the page covers only some rows.

## Widgets on your own page

```rust
let widgets = Widgets::new(|_| async { Ok(vec![Stat::make("Users", 3).into()]) });
let deferred = widgets.defer(&request);
```

Put `deferred` in the page's props under the name the component passes to `DeferredWidgets`:

```tsx
<DeferredWidgets data="widgets" widgets={widgets} />
```

`Widgets::load(&request)` builds them immediately instead.

## Gotchas

- Use `tenancy::query::<M>()` or `scope.query::<M>()`, not `M::query()`, in a tenant panel; `TenantQueryAudit` flags the difference in tests.
- A `Panel::widgets` closure cannot read dashboard filters; use `scoped_widgets`.
- A failing `LazyWidget` shows an error card for that widget only.
- `Widget::visible(bool)` is a value you compute; `LazyWidget::visible_when` is an async closure and avoids running the query.
