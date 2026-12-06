use laravel_admin::timezone::{local_to_utc, utc_to_local};
use laravel_admin::{Column, DateColumn, DateTimePicker, Form, Panel};

#[test]
fn utc_converts_to_the_wall_clock_and_back() {
    assert_eq!(
        utc_to_local("2026-12-02T10:30:00Z", "Europe/Berlin").unwrap(),
        "2026-12-02T11:30:00"
    );
    assert_eq!(
        utc_to_local("2026-07-02T10:30:00Z", "Europe/Berlin").unwrap(),
        "2026-07-02T12:30:00"
    );
    assert_eq!(
        local_to_utc("2026-12-02T11:30", "Europe/Berlin").unwrap(),
        "2026-12-02T10:30:00Z"
    );
    assert_eq!(
        local_to_utc("2026-07-02T12:30:00", "Europe/Berlin").unwrap(),
        "2026-07-02T10:30:00Z"
    );
    assert_eq!(local_to_utc("2026-12-02T10:30", "UTC").unwrap(), "2026-12-02T10:30:00Z");
}

#[test]
fn the_spring_forward_boundary_uses_the_offset_in_force() {
    assert_eq!(
        utc_to_local("2026-03-08T06:59:00Z", "America/New_York").unwrap(),
        "2026-03-08T01:59:00"
    );
    assert_eq!(
        utc_to_local("2026-03-08T07:00:00Z", "America/New_York").unwrap(),
        "2026-03-08T03:00:00"
    );
    assert_eq!(
        local_to_utc("2026-03-08T01:59", "America/New_York").unwrap(),
        "2026-03-08T06:59:00Z"
    );
    assert_eq!(
        local_to_utc("2026-03-08T03:00", "America/New_York").unwrap(),
        "2026-03-08T07:00:00Z"
    );
    assert_eq!(
        local_to_utc("2026-03-08T02:30", "America/New_York").unwrap(),
        "2026-03-08T07:30:00Z"
    );
}

#[test]
fn the_fall_back_boundary_resolves_to_the_first_occurrence() {
    assert_eq!(
        local_to_utc("2026-11-01T01:30", "America/New_York").unwrap(),
        "2026-11-01T05:30:00Z"
    );
    assert_eq!(
        utc_to_local("2026-11-01T05:30:00Z", "America/New_York").unwrap(),
        "2026-11-01T01:30:00"
    );
    assert_eq!(
        utc_to_local("2026-11-01T06:30:00Z", "America/New_York").unwrap(),
        "2026-11-01T01:30:00"
    );
    assert_eq!(
        local_to_utc("2026-11-01T02:00", "America/New_York").unwrap(),
        "2026-11-01T07:00:00Z"
    );
}

#[test]
fn unknown_zones_and_values_fail() {
    assert!(utc_to_local("2026-12-02T10:30:00Z", "Mars/Base").is_err());
    assert!(utc_to_local("tomorrow", "UTC").is_err());
    assert!(local_to_utc("soon", "UTC").is_err());
}

fn props<T: Into<laravel_admin::Component>>(field: T) -> serde_json::Value {
    let form = Form::make().field(field);
    serde_json::to_value(&form.fields[0]).unwrap()["props"].clone()
}

#[test]
fn fields_columns_and_panels_take_a_zone() {
    assert_eq!(
        props(DateTimePicker::make("starts_at").timezone("Europe/Berlin"))["timezone"],
        "Europe/Berlin"
    );
    assert_eq!(
        props(DateTimePicker::make("starts_at").browser_timezone())["timezone"],
        "browser"
    );
    let column: Column = DateColumn::make("starts_at").timezone("Asia/Tokyo").into();
    assert_eq!(serde_json::to_value(column).unwrap()["props"]["timezone"], "Asia/Tokyo");
    let _ = Panel::default().timezone("America/New_York").browser_timezone();
}

#[test]
#[should_panic(expected = "not an IANA time zone")]
fn an_unknown_zone_is_refused_when_building() {
    let _ = DateTimePicker::make("starts_at").timezone("Mars/Base");
}
