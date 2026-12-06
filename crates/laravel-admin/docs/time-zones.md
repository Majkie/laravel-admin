# Time zones

Date-times are stored and sent as UTC. The panel shows and edits them in a zone you choose. Without configuration the panel uses UTC.

```rust
panel.timezone("Europe/Berlin")
```

Or use each user's own browser zone:

```rust
panel.browser_timezone()
```

`timezone` panics at boot when the name is not an IANA zone such as `Europe/Berlin`.

## Overrides

| Where | Method |
| --- | --- |
| Form field | `DateTimePicker::make("starts_at").timezone("Asia/Tokyo")` or `.browser_timezone()` |
| Table column | `DateColumn::make("starts_at").date_time().timezone("Asia/Tokyo")` or `.browser_timezone()`; `TextColumn::make(..).date_time()` takes the same two methods |
| Date range filter | `DateRangeFilter::make("starts_at").timezone("Asia/Tokyo")` |
| Infolist entry | `TextEntry::make("starts_at").date_time().timezone("Asia/Tokyo")` |

The field or column setting beats the panel's. Requests and the database still carry UTC; the browser converts when the user types and the panel converts what it shows.

A `DatePicker` holds a calendar date (`YYYY-MM-DD`, a `civil::Date`) and a `TimePicker` a time of day (`HH:MM`); neither is converted.

## Rust helpers

```rust
use laravel_admin::timezone::{local_to_utc, utc_to_local};

let local = utc_to_local("2026-12-02T10:30:00Z", "Europe/Berlin")?;
assert_eq!(local, "2026-12-02T11:30:00");
assert_eq!(local_to_utc(&local, "Europe/Berlin")?, "2026-12-02T10:30:00Z");
```

A local time that does not exist because the clocks skipped it moves forward by the skipped hour; a time that happens twice resolves to its first occurrence, as the date-time field does in the browser. Both functions fail for an unparseable value or an unknown zone.

## Gotchas

- Exports and MCP carry the stored UTC value; no zone is applied unless the column has `export_using`.
- `DateRangeFilter`, `QueryBuilder::date` and `DashboardFilter::date_range` compare the days of the panel's zone (or the filter's `.timezone(..)`): "today" and "last 7 days" are resolved there, and the range becomes UTC bounds in the query, so a 23-hour day at a clock change is handled. Without a panel zone the stored UTC day is compared.
- These filters assume a timestamp column. For a `DATE` column (no time of day) use `DateRangeFilter::calendar_dates()`, `QueryBuilder::calendar_date(column)` or `Period::calendar_condition(column)`, which compare the stored day in no zone.
- With `browser_timezone()` the server does not know the visitor's zone, so these filters fall back to the stored UTC day.
- `TextColumn::date_time()` follows the panel's zone like `DateColumn`.
