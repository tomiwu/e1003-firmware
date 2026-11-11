//! Tests for the home weather block. Invented data only.

use alloc::vec::Vec;

use crate::contract::{HourlyEntry, Time, parse};
use crate::day_list::{DayListView, fit};
use crate::home::weather::{self, WeatherMode, hourly_start, layout_regions, weather_mode};
use crate::layout as l;

const SIX_EVENTS: &str = include_str!("../../../../e1003-sim/fixtures/six-events.json");
const DENSE_DAY: &str = include_str!("../../../../e1003-sim/fixtures/dense-day.json");

const ROOM: i32 = l::LIST_BOTTOM - l::LIST_TOP;

fn t(hour: u8) -> Time {
    Time { hour, minute: 0 }
}

fn assert_same_fit(all_day: bool, timed: usize, room: i32, mode: WeatherMode) {
    let base = fit(all_day, timed, room);
    let reduced = fit(all_day, timed, room - mode.height());
    assert_eq!(base.shown, reduced.shown, "shown count");
    assert_eq!(base.more, reduced.more, "+N count");
}

#[test]
fn mode_for_zero_four_seven_and_twelve_timed_events() {
    assert_eq!(weather_mode(false, 0, ROOM), WeatherMode::Full);
    assert_eq!(weather_mode(false, 4, ROOM), WeatherMode::Full);
    assert_eq!(weather_mode(false, 7, ROOM), WeatherMode::Compact);
    assert_eq!(weather_mode(false, 12, ROOM), WeatherMode::Hidden);
    for (timed, mode) in [
        (0, WeatherMode::Full),
        (4, WeatherMode::Full),
        (7, WeatherMode::Compact),
    ] {
        assert_same_fit(false, timed, ROOM, mode);
    }
}

#[test]
fn mode_with_all_day_row() {
    assert_eq!(weather_mode(true, 4, ROOM), WeatherMode::Full);
    assert_eq!(weather_mode(true, 7, ROOM), WeatherMode::Line);
    assert_same_fit(true, 6, ROOM, WeatherMode::Compact);
}

#[test]
fn mode_without_weather_data_is_hidden() {
    let body = br#"{"v":1,"month":"2031-03","events":[]}"#;
    let data = parse(body).unwrap();
    assert_eq!(
        weather::weather_mode_for_data(&data, false, 4, ROOM),
        WeatherMode::Hidden
    );
}

#[test]
fn hourly_start_skips_hours_before_now() {
    let hours = [
        HourlyEntry {
            time: t(8),
            temp_tenths: 100,
            precip_hundredths: 0,
            code: 2,
        },
        HourlyEntry {
            time: t(10),
            temp_tenths: 120,
            precip_hundredths: 0,
            code: 2,
        },
    ];
    assert_eq!(
        hourly_start(
            &hours,
            Time {
                hour: 10,
                minute: 30
            }
        ),
        1
    );
}

fn intersects(a: l::Rect, b: l::Rect) -> bool {
    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
}

fn assert_no_overlap(regions: &[l::Rect]) {
    for (i, a) in regions.iter().enumerate() {
        for b in regions.iter().skip(i + 1) {
            assert!(!intersects(*a, *b), "overlap {a:?} and {b:?}");
        }
    }
}

fn layout_from_fixture(json: &str) -> Vec<l::Rect> {
    let data = parse(json.as_bytes()).unwrap();
    let today = crate::contract::Date {
        year: 2031,
        month: 3,
        day: 10,
    };
    let now = Time {
        hour: 10,
        minute: 30,
    };
    let view = DayListView::new(today, today, now, &data.events);
    let (all_day, timed) = view.rows();
    let mode = weather::weather_mode_for_data(
        &data,
        !all_day.is_empty(),
        timed.len(),
        l::LIST_BOTTOM - view.top(),
    );
    let list_bottom = if mode == WeatherMode::Hidden {
        l::LIST_BOTTOM
    } else {
        l::LIST_BOTTOM - mode.height()
    };
    let view = view.list_bottom(list_bottom);
    let fit = view.fit();
    layout_regions(view.top(), fit, mode)
}

#[test]
fn six_events_layout_has_no_overlap() {
    assert_no_overlap(&layout_from_fixture(SIX_EVENTS));
}

#[test]
fn dense_day_layout_has_no_overlap() {
    assert_no_overlap(&layout_from_fixture(DENSE_DAY));
}

#[test]
fn six_events_uses_compact_mode() {
    let data = parse(SIX_EVENTS.as_bytes()).unwrap();
    let today = crate::contract::Date {
        year: 2031,
        month: 3,
        day: 10,
    };
    let view = DayListView::new(
        today,
        today,
        Time {
            hour: 10,
            minute: 30,
        },
        &data.events,
    );
    let (all_day, timed) = view.rows();
    assert_eq!(
        weather::weather_mode_for_data(
            &data,
            !all_day.is_empty(),
            timed.len(),
            l::LIST_BOTTOM - view.top(),
        ),
        WeatherMode::Compact
    );
}

#[test]
fn dense_day_hides_the_block() {
    let data = parse(DENSE_DAY.as_bytes()).unwrap();
    let today = crate::contract::Date {
        year: 2031,
        month: 3,
        day: 10,
    };
    let view = DayListView::new(
        today,
        today,
        Time {
            hour: 10,
            minute: 30,
        },
        &data.events,
    );
    let (all_day, timed) = view.rows();
    assert_eq!(
        weather::weather_mode_for_data(
            &data,
            !all_day.is_empty(),
            timed.len(),
            l::LIST_BOTTOM - view.top(),
        ),
        WeatherMode::Hidden
    );
}
