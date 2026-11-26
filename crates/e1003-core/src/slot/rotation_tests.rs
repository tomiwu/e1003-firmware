use alloc::format;
use alloc::vec;

use super::LowerWidgetView::{Clothes, Meteogram, Quote};
use super::{LowerWidgetView, rotation_widget};
use crate::contract::{
    DEFAULT_DWELL_MIN, Date, InfoSlotSchedule, ScheduleWindow, Time, Weekdays, parse,
};
use crate::refresh_policy::LocalTime;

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

fn schedule_of(field: &str) -> (InfoSlotSchedule, u8) {
    let body = format!(r#"{{"month":"2031-03","events":[],"info_slot_schedule":{field}}}"#);
    let data = parse(body.as_bytes()).unwrap();
    (data.info_slot_schedule, data.widget_warnings)
}

fn default_widget(day: u8, hour: u8, minute: u8) -> Option<LowerWidgetView> {
    rotation_widget(at(day, hour, minute), &InfoSlotSchedule::default())
}

#[test]
fn missing_field_gives_the_default_window() {
    let data = parse(br#"{"month":"2031-03","events":[]}"#).unwrap();
    assert_eq!(data.info_slot_schedule, InfoSlotSchedule::default());
    assert_eq!(data.widget_warnings, 0);
    let window = &data.info_slot_schedule.windows[0];
    assert_eq!(window.dwell_min, DEFAULT_DWELL_MIN);
    assert_eq!(window.widgets, [Quote, Clothes, Meteogram]);
    assert_eq!(Some(window.start), Time::parse("06:30"));
    assert_eq!(Some(window.end), Time::parse("08:30"));
}

/// Step `n` is `minutes since 06:30 / 15 % 3`. The window has 8 steps, so the last step
/// (08:15 to 08:30) is step 7: clothes.
#[test]
fn default_window_steps_every_fifteen_minutes() {
    for (hour, minute, want) in [
        (6, 29, None),
        (6, 30, Some(Quote)),
        (6, 44, Some(Quote)),
        (6, 45, Some(Clothes)),
        (7, 0, Some(Meteogram)),
        (7, 15, Some(Quote)),
        (7, 45, Some(Meteogram)),
        (8, 0, Some(Quote)),
        (8, 15, Some(Clothes)),
        (8, 29, Some(Clothes)),
        (8, 30, None),
        (12, 0, None),
    ] {
        assert_eq!(
            default_widget(MONDAY, hour, minute),
            want,
            "{hour}:{minute}"
        );
    }
}

#[test]
fn default_window_is_monday_to_friday() {
    assert_eq!(default_widget(FRIDAY, 8, 29), Some(Clothes));
    assert_eq!(default_widget(SATURDAY, 7, 0), None);
    assert_eq!(default_widget(SUNDAY, 7, 0), None);
}

#[test]
fn empty_windows_turn_the_rotation_off() {
    let (schedule, warnings) = schedule_of(r#"{"windows":[]}"#);
    assert_eq!(schedule.windows.len(), 0);
    assert_eq!(warnings, 0);
    assert_eq!(rotation_widget(at(MONDAY, 7, 0), &schedule), None);
}

#[test]
fn bad_block_gives_the_default_and_a_warning() {
    for field in [r#"{"windows":7}"#, r"{}", "[]", "null"] {
        let (schedule, warnings) = schedule_of(field);
        assert_eq!(schedule, InfoSlotSchedule::default(), "{field}");
        assert_eq!(warnings, u8::from(field != "null"), "{field}");
    }
}

fn fixture_schedule() -> (InfoSlotSchedule, u8) {
    let body = include_bytes!("../../tests/fixtures/valid/info-slot-schedule.json");
    let data = parse(body).unwrap();
    (data.info_slot_schedule, data.widget_warnings)
}

#[test]
fn fixture_drops_the_bad_window_and_skips_unknown_ids() {
    let (schedule, warnings) = fixture_schedule();
    assert_eq!(schedule.windows.len(), 2, "bad window dropped");
    assert_eq!(warnings, 1);
    assert_eq!(schedule.windows[0].widgets, [Meteogram, Quote]);
    assert_eq!(schedule.windows[1].dwell_min, DEFAULT_DWELL_MIN);
}

#[test]
fn fixture_window_and_order_are_honoured() {
    let (schedule, _) = fixture_schedule();
    for (day, hour, minute, want) in [
        (SATURDAY, 9, 0, Some(Meteogram)),
        (SATURDAY, 9, 20, Some(Quote)),
        (SUNDAY, 9, 40, Some(Meteogram)),
        (SUNDAY, 10, 0, None),
        (MONDAY, 7, 0, None),
        (MONDAY, 18, 59, Some(Clothes)),
        (FRIDAY, 18, 30, None),
    ] {
        let got = rotation_widget(at(day, hour, minute), &schedule);
        assert_eq!(got, want, "day {day} {hour}:{minute}");
    }
}

#[test]
fn invalid_windows_are_dropped() {
    let good = r#"{"days":["mon"],"start":"07:00","end":"08:00","widgets":["clothes"]}"#;
    for bad in [
        r#"{"days":["mon"],"start":"7:00","end":"08:00","widgets":["quote"]}"#,
        r#"{"days":["mon"],"start":"08:00","end":"08:00","widgets":["quote"]}"#,
        r#"{"days":["mon"],"start":"09:00","end":"08:00","widgets":["quote"]}"#,
        r#"{"days":["mon"],"start":"07:00","end":"08:00","dwell_min":0,"widgets":["quote"]}"#,
        r#"{"days":["mon"],"start":"07:00","end":"08:00","dwell_min":-5,"widgets":["quote"]}"#,
        r#"{"days":[],"start":"07:00","end":"08:00","widgets":["quote"]}"#,
        r#"{"days":["noday"],"start":"07:00","end":"08:00","widgets":["quote"]}"#,
        r#"{"days":["mon"],"start":"07:00","end":"08:00","widgets":["radio"]}"#,
        r#"{"days":["mon"],"start":"07:00","end":"08:00"}"#,
        r#""mon 07:00""#,
    ] {
        let (schedule, warnings) = schedule_of(&format!(r#"{{"windows":[{bad},{good}]}}"#));
        assert_eq!(schedule.windows.len(), 1, "{bad}");
        assert_eq!(schedule.windows[0].widgets, [Clothes], "{bad}");
        assert_eq!(warnings, 1, "{bad}");
    }
}

#[test]
fn only_bad_windows_give_the_default() {
    let bad = r#"{"days":["mon"],"start":"07:00","end":"06:00","widgets":["quote"]}"#;
    let (schedule, warnings) = schedule_of(&format!(r#"{{"windows":[{bad}]}}"#));
    assert_eq!(schedule, InfoSlotSchedule::default());
    assert_eq!(warnings, 1);
}

#[test]
fn late_wake_shows_the_step_of_the_clock() {
    let schedule = InfoSlotSchedule {
        windows: vec![ScheduleWindow {
            days: Weekdays::WORKDAYS,
            start: Time { hour: 6, minute: 0 },
            end: Time {
                hour: 23,
                minute: 0,
            },
            dwell_min: 1,
            widgets: vec![Quote, Clothes],
        }],
    };
    assert_eq!(rotation_widget(at(MONDAY, 6, 3), &schedule), Some(Clothes));
    assert_eq!(rotation_widget(at(MONDAY, 22, 58), &schedule), Some(Quote));
}

#[test]
fn first_matching_window_wins() {
    let (schedule, _) = schedule_of(
        r#"{"windows":[
            {"days":["mon"],"start":"07:00","end":"08:00","widgets":["clothes"]},
            {"days":["mon"],"start":"06:00","end":"09:00","widgets":["meteogram"]}
        ]}"#,
    );
    assert_eq!(rotation_widget(at(MONDAY, 7, 30), &schedule), Some(Clothes));
    assert_eq!(
        rotation_widget(at(MONDAY, 8, 30), &schedule),
        Some(Meteogram)
    );
}

#[test]
fn weekdays_ignore_values_out_of_range() {
    assert!(Weekdays::WORKDAYS.contains(0));
    assert!(!Weekdays::WORKDAYS.contains(5));
    assert!(!Weekdays::WORKDAYS.contains(7));
    assert!(!Weekdays::WORKDAYS.contains(200));
}

#[test]
fn zero_dwell_or_no_widgets_gives_no_widget() {
    let mut window = InfoSlotSchedule::default().windows[0].clone();
    window.dwell_min = 0;
    let zero_dwell = InfoSlotSchedule {
        windows: vec![window.clone()],
    };
    assert_eq!(rotation_widget(at(MONDAY, 7, 0), &zero_dwell), None);
    window.dwell_min = DEFAULT_DWELL_MIN;
    window.widgets.clear();
    let no_widgets = InfoSlotSchedule {
        windows: vec![window],
    };
    assert_eq!(rotation_widget(at(MONDAY, 7, 0), &no_widgets), None);
}
