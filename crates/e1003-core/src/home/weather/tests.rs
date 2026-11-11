//! Tests for the home weather block. Invented data only.

use alloc::vec::Vec;

use crate::contract::{HourlyEntry, Time, parse};
use crate::day_list::DayListView;
use crate::home::weather::{self, WeatherMode, hourly_start, layout_regions};
use crate::layout as l;

const SIX_EVENTS: &str = include_str!("../../../../e1003-sim/fixtures/six-events.json");
const DENSE_DAY: &str = include_str!("../../../../e1003-sim/fixtures/dense-day.json");

fn t(hour: u8) -> Time {
    Time { hour, minute: 0 }
}

#[test]
fn home_hides_the_inline_weather_block() {
    let data = parse(SIX_EVENTS.as_bytes()).unwrap();
    let home = crate::home::Home {
        data: &data,
        today: crate::contract::Date {
            year: 2031,
            month: 3,
            day: 10,
        },
        now: Time {
            hour: 10,
            minute: 0,
        },
        month: crate::contract::Month {
            year: 2031,
            month: 3,
        },
        selected: crate::contract::Date {
            year: 2031,
            month: 3,
            day: 10,
        },
        slot: crate::slot::SlotState::default(),
        overlay: crate::payment_list::Overlay::None,
        hold: 0,
        icons: crate::status::StatusIcons::default(),
        battery: None,
        dot: false,
    };
    assert_eq!(home.weather_block_mode(), WeatherMode::Hidden);
}

#[test]
fn mode_without_weather_data_is_hidden() {
    let body = br#"{"v":1,"month":"2031-03","events":[]}"#;
    let data = parse(body).unwrap();
    assert_eq!(
        weather::weather_mode_for_data(&data, false, 4, l::LIST_NORMAL_H),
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
    let (all_day, timed): (Vec<_>, Vec<_>) = data
        .events
        .iter()
        .filter(|e| e.date == today)
        .partition(|e| e.all_day || e.start.is_none());
    let count = all_day.len() + timed.len();
    let col = l::right_column_layout(count, false);
    let view =
        DayListView::new(today, today, now, &data.events).list_bottom(col.list.y + col.list.h);
    let fit = view.fit();
    layout_regions(view.top(), fit, WeatherMode::Hidden, col.lower)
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
fn six_events_uses_the_normal_split() {
    let data = parse(SIX_EVENTS.as_bytes()).unwrap();
    let today = crate::contract::Date {
        year: 2031,
        month: 3,
        day: 10,
    };
    let on_day = data.events.iter().filter(|e| e.date == today).count();
    assert_eq!(
        l::right_column_layout(on_day, false).split,
        l::RightColumnSplit::Normal
    );
}

#[test]
fn dense_day_uses_the_dense_split() {
    let data = parse(DENSE_DAY.as_bytes()).unwrap();
    let today = crate::contract::Date {
        year: 2031,
        month: 3,
        day: 10,
    };
    let on_day = data.events.iter().filter(|e| e.date == today).count();
    assert_eq!(
        l::right_column_layout(on_day, false).split,
        l::RightColumnSplit::Dense
    );
}
