//! Time zones for date-time fields and columns.
//!
//! Values are stored and sent as UTC. A panel shows and edits them in its [`Panel::timezone`](crate::Panel::timezone),
//! a field in its own [`DateTimePicker::timezone`](crate::DateTimePicker::timezone), and both fall back to the
//! browser's zone with `browser_timezone`. [`utc_to_local`] and [`local_to_utc`] do the same conversion in Rust.
//!
//! ```
//! use laravel_admin::timezone::{local_to_utc, utc_to_local};
//!
//! let local = utc_to_local("2026-12-02T10:30:00Z", "Europe/Berlin").unwrap();
//! assert_eq!(local, "2026-12-02T11:30:00");
//! assert_eq!(local_to_utc(&local, "Europe/Berlin").unwrap(), "2026-12-02T10:30:00Z");
//! ```

use laravel::db::{Condition, col};
use laravel::time::{Timestamp, ToSpan, civil, tz::TimeZone};

pub(crate) const BROWSER: &str = "browser";

const CONTEXT_KEY: &str = "laravel_admin.timezone";

pub(crate) fn begin(zone: Option<&str>) {
    if laravel::context::Context::current().is_some()
        && let Some(zone) = zone.filter(|zone| *zone != BROWSER)
    {
        laravel::context::add_hidden(CONTEXT_KEY, zone.to_owned());
    }
}

pub(crate) fn current() -> Option<String> {
    laravel::context::Context::current()?;
    laravel::context::get_hidden::<String>(CONTEXT_KEY)
}

pub(crate) fn resolve(zone: Option<&str>) -> Option<TimeZone> {
    let name = zone.map(str::to_owned).or_else(current)?;
    if name == BROWSER {
        return None;
    }
    TimeZone::get(&name).ok()
}

pub(crate) fn today(zone: Option<&TimeZone>) -> civil::Date {
    let now = laravel::now();
    match zone {
        Some(zone) => now.timestamp().to_zoned_datetime(zone.clone()).date(),
        None => now.date(),
    }
}

pub(crate) fn day_start(day: civil::Date, zone: &TimeZone) -> Timestamp {
    zone.to_timestamp(day.at(0, 0, 0, 0))
        .unwrap_or_else(|_| TimeZone::UTC.to_timestamp(day.at(0, 0, 0, 0)).unwrap_or_default())
}

pub(crate) fn day_bounds(
    from: Option<civil::Date>,
    to: Option<civil::Date>,
    zone: &TimeZone,
) -> (Option<Timestamp>, Option<Timestamp>) {
    let after = |day: civil::Date| day.checked_add(1.days()).unwrap_or(day);
    (
        from.map(|day| day_start(day, zone)),
        to.map(|day| day_start(after(day), zone)),
    )
}

pub(crate) fn between(
    column: &str,
    from: Option<civil::Date>,
    to: Option<civil::Date>,
    zone: Option<&TimeZone>,
) -> Condition {
    let Some(zone) = zone else {
        let day = col(column).date();
        return match (from, to) {
            (Some(from), Some(to)) => day.clone().ge(from) & day.le(to),
            (Some(from), None) => day.ge(from),
            (None, Some(to)) => day.le(to),
            (None, None) => laravel::db::all(Vec::<Condition>::new()),
        };
    };
    match day_bounds(from, to, zone) {
        (Some(start), Some(end)) => col(column).ge(start) & col(column).lt(end),
        (Some(start), None) => col(column).ge(start),
        (None, Some(end)) => col(column).lt(end),
        (None, None) => laravel::db::all(Vec::<Condition>::new()),
    }
}

/// The wall-clock time `utc` (an RFC 3339 timestamp) shows in the IANA zone `timezone`, as `YYYY-MM-DDTHH:MM:SS`.
///
/// # Errors
///
/// Fails when `utc` is not a timestamp or the zone is unknown.
pub fn utc_to_local(utc: &str, timezone: &str) -> laravel::Result<String> {
    let timestamp: Timestamp = utc.parse().map_err(invalid)?;
    let zoned = timestamp.to_zoned_datetime(TimeZone::get(timezone).map_err(invalid)?);
    Ok(zoned.strftime("%Y-%m-%dT%H:%M:%S").to_string())
}

/// The UTC timestamp, as `YYYY-MM-DDTHH:MM:SSZ`, of the wall-clock time `local` (`YYYY-MM-DDTHH:MM[:SS]`) in `timezone`.
///
/// A time that does not exist because the clocks skipped it moves forward by the skipped hour, and a time
/// that happens twice resolves to its first occurrence, as the date-time field does in the browser.
///
/// # Errors
///
/// Fails when `local` is not a date and time or the zone is unknown.
pub fn local_to_utc(local: &str, timezone: &str) -> laravel::Result<String> {
    let datetime: civil::DateTime = local.parse().map_err(invalid)?;
    let timestamp = TimeZone::get(timezone)
        .map_err(invalid)?
        .to_timestamp(datetime)
        .map_err(invalid)?;
    Ok(timestamp.strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
}

pub(crate) fn is_known(timezone: &str) -> bool {
    timezone == BROWSER || TimeZone::get(timezone).is_ok()
}

pub(crate) fn checked(timezone: impl Into<String>) -> String {
    let timezone = timezone.into();
    assert!(
        is_known(&timezone),
        "`{timezone}` is not an IANA time zone such as `Europe/Berlin`"
    );
    timezone
}

fn invalid(error: impl std::fmt::Display) -> laravel::Error {
    laravel::Error::msg(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(from: &str, to: &str, zone: &str) -> (String, String) {
        let zone = TimeZone::get(zone).unwrap();
        let (start, end) = day_bounds(from.parse().ok(), to.parse().ok(), &zone);
        (start.unwrap().to_string(), end.unwrap().to_string())
    }

    #[test]
    fn a_day_starts_at_its_local_midnight() {
        assert_eq!(
            bounds("2026-12-02", "2026-12-02", "Asia/Tokyo"),
            ("2026-12-01T15:00:00Z".into(), "2026-12-02T15:00:00Z".into())
        );
    }

    #[test]
    fn a_day_crossing_a_clock_change_is_23_hours_long() {
        assert_eq!(
            bounds("2026-03-29", "2026-03-29", "Europe/Berlin"),
            ("2026-03-28T23:00:00Z".into(), "2026-03-29T22:00:00Z".into())
        );
        assert_eq!(
            bounds("2026-10-25", "2026-10-25", "Europe/Berlin"),
            ("2026-10-24T22:00:00Z".into(), "2026-10-25T23:00:00Z".into())
        );
    }
}
