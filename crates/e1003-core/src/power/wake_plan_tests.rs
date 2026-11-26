use alloc::format;
use alloc::vec;

use super::{WAKE_EVERY_S, next_wake_s};
use crate::contract::{Date, InfoSlotSchedule, ScheduleWindow, Time, Weekdays, parse};
use crate::refresh_policy::LocalTime;
use crate::slot::LowerWidgetView::Quote;
use crate::slot::rotation_step;

const MONDAY: u8 = 10;
const FRIDAY: u8 = 14;
const SATURDAY: u8 = 15;
const SUNDAY: u8 = 16;

fn at(day: u8, hour: u8, minute: u8) -> LocalTime {
    LocalTime {
        date: Date {
            year: 2031,
            month: 3,
            day,
        },
        hour,
        minute,
    }
}

fn schedule_of(field: &str) -> InfoSlotSchedule {
    let body = format!(r#"{{"month":"2031-03","events":[],"info_slot_schedule":{field}}}"#);
    parse(body.as_bytes()).unwrap().info_slot_schedule
}

fn time(hour: u8, minute: u8) -> Time {
    Time { hour, minute }
}

#[test]
fn default_window_plans_the_wake_examples() {
    let schedule = InfoSlotSchedule::default();
    for (day, hour, minute, want) in [
        (MONDAY, 6, 0, 1800),
        (MONDAY, 6, 20, 600),
        (MONDAY, 6, 30, 900),
        (MONDAY, 6, 44, 60),
        (MONDAY, 7, 59, 60),
        (FRIDAY, 8, 20, 600),
        (FRIDAY, 8, 30, 1800),
        (SATURDAY, 12, 0, 1800),
        (SATURDAY, 6, 20, 1800),
    ] {
        let got = next_wake_s(at(day, hour, minute), &schedule);
        assert_eq!(got, want, "day {day} {hour:02}:{minute:02}");
    }
}

#[test]
fn missing_field_uses_the_default_window() {
    let schedule = parse(br#"{"month":"2031-03","events":[]}"#)
        .unwrap()
        .info_slot_schedule;
    assert_eq!(next_wake_s(at(MONDAY, 6, 20), &schedule), 600);
    assert_eq!(next_wake_s(at(MONDAY, 6, 44), &schedule), 60);
}

#[test]
fn no_windows_always_gives_the_usual_period() {
    let schedule = schedule_of(r#"{"windows":[]}"#);
    for hour in 0..24 {
        for minute in [0, 14, 15, 20, 29, 30, 44, 59] {
            let got = next_wake_s(at(MONDAY, hour, minute), &schedule);
            assert_eq!(got, WAKE_EVERY_S, "{hour:02}:{minute:02}");
        }
    }
}

#[test]
fn a_custom_window_from_the_body_drives_the_plan() {
    let schedule = schedule_of(
        r#"{"windows":[{"days":["sat"],"start":"10:00","end":"10:05","dwell_min":2,
        "widgets":["meteogram","quote"]}]}"#,
    );
    for (day, hour, minute, want) in [
        (SATURDAY, 9, 50, 600),
        (SATURDAY, 10, 0, 120),
        (SATURDAY, 10, 1, 60),
        (SATURDAY, 10, 3, 60),
        (SATURDAY, 10, 4, 60),
        (SATURDAY, 10, 5, 1800),
        (MONDAY, 6, 20, 1800),
    ] {
        let got = next_wake_s(at(day, hour, minute), &schedule);
        assert_eq!(got, want, "day {day} {hour:02}:{minute:02}");
    }
}

#[test]
fn one_minute_dwell_wakes_every_minute() {
    let schedule = schedule_of(
        r#"{"windows":[{"days":["mon"],"start":"10:00","end":"11:00","dwell_min":1,
        "widgets":["clothes","meteogram","quote"]}]}"#,
    );
    assert_eq!(next_wake_s(at(MONDAY, 10, 30), &schedule), 60);
    assert_eq!(next_wake_s(at(MONDAY, 10, 59), &schedule), 60);
    assert_eq!(next_wake_s(at(MONDAY, 11, 0), &schedule), WAKE_EVERY_S);
}

#[test]
fn a_window_after_midnight_is_planned_from_the_day_before() {
    let schedule = InfoSlotSchedule {
        windows: vec![ScheduleWindow {
            days: Weekdays::WORKDAYS,
            start: time(0, 10),
            end: time(1, 0),
            dwell_min: 15,
            widgets: vec![Quote],
        }],
    };
    assert_eq!(next_wake_s(at(SUNDAY, 23, 50), &schedule), 1200);
    assert_eq!(next_wake_s(at(FRIDAY, 23, 50), &schedule), WAKE_EVERY_S);
}

#[test]
fn the_earliest_boundary_of_all_windows_wins() {
    let window = |start, end| ScheduleWindow {
        days: Weekdays::WORKDAYS,
        start,
        end,
        dwell_min: 15,
        widgets: vec![Quote],
    };
    let schedule = InfoSlotSchedule {
        windows: vec![
            window(time(7, 0), time(8, 0)),
            window(time(6, 50), time(7, 5)),
        ],
    };
    assert_eq!(next_wake_s(at(MONDAY, 6, 40), &schedule), 600);
    assert_eq!(next_wake_s(at(MONDAY, 7, 2), &schedule), 180);
}

#[test]
fn zero_dwell_wakes_at_the_window_end() {
    let schedule = InfoSlotSchedule {
        windows: vec![ScheduleWindow {
            days: Weekdays::WORKDAYS,
            start: time(6, 30),
            end: time(6, 50),
            dwell_min: 0,
            widgets: vec![Quote],
        }],
    };
    assert_eq!(next_wake_s(at(MONDAY, 6, 35), &schedule), 900);
}

/// The `rotation-home` device fixture (dwell 1) at the fixture clock (Monday 10:30).
#[test]
fn rotation_home_fixture_wakes_after_one_minute() {
    let body = include_bytes!("../../../e1003-sim/fixtures/rotation-home.json");
    let schedule = parse(body).unwrap().info_slot_schedule;
    assert_eq!(next_wake_s(at(MONDAY, 10, 30), &schedule), 60);
}

fn minute_at(day: u8, minute: u16) -> LocalTime {
    let hour = u8::try_from(minute / 60).unwrap();
    let minute = u8::try_from(minute % 60).unwrap();
    at(day, hour, minute)
}

/// The rotation step stays the same until the planned wake, at each minute of a week.
#[test]
fn no_step_change_comes_before_the_wake() {
    let schedule = InfoSlotSchedule::default();
    for day in MONDAY..=SUNDAY {
        for now in 0..24 * 60 {
            let wake_min = u16::try_from(next_wake_s(minute_at(day, now), &schedule) / 60).unwrap();
            let shown = rotation_step(minute_at(day, now), &schedule);
            for later in now + 1..(now + wake_min).min(24 * 60) {
                let step = rotation_step(minute_at(day, later), &schedule);
                assert_eq!(step, shown, "day {day} minute {now} +{}", later - now);
            }
        }
    }
}
