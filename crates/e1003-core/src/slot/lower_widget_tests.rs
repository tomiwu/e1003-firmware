//! Issue 190: the lower widget returns to the quote on tap or refresh.

use crate::contract::{Data, Time, parse};
use crate::home::Home;
use crate::layout::{METEOGRAM_CHIP, QUOTE_CHIP, WEATHER_BUTTON};
use crate::payment_list::Overlay;
use crate::power::{self, BootAction, WAKE_EVERY_S, Wake, needs_draw_after_fetch};
use crate::slot::{LowerWidgetResetReason, LowerWidgetView, SlotState, SlotView};
use crate::status::StatusIcons;

const TODAY: crate::contract::Date = crate::contract::Date {
    year: 2031,
    month: 3,
    day: 10,
};

fn weather_body() -> alloc::vec::Vec<u8> {
    br#"{"v":1,"month":"2031-03","events":[],
"widgets":{"quote":{"text":"Invented.","author":"Invented"}},
"weather":{"now":{"temp":8,"icon":2},
"hourly":[{"time":"06:00","temp":7,"precip":0.0,"icon":2,"cloud":40},
{"time":"07:00","temp":8,"precip":0.0,"icon":2,"cloud":40},
{"time":"08:00","temp":8,"precip":0.0,"icon":2,"cloud":40},
{"time":"09:00","temp":8,"precip":0.0,"icon":2,"cloud":40},
{"time":"10:00","temp":8,"precip":0.0,"icon":2,"cloud":40},
{"time":"11:00","temp":8,"precip":0.5,"icon":61,"cloud":80},
{"time":"12:00","temp":9,"precip":0.0,"icon":2,"cloud":40},
{"time":"13:00","temp":9,"precip":0.0,"icon":2,"cloud":40}]}}"#
        .to_vec()
}

fn dress_weather_body() -> alloc::vec::Vec<u8> {
    include_bytes!("../../tests/fixtures/valid/dress-four.json").to_vec()
}

fn home(data: &Data) -> Home<'_> {
    Home {
        data,
        today: TODAY,
        now: Time {
            hour: 10,
            minute: 30,
        },
        month: TODAY.month(),
        selected: TODAY,
        slot: SlotState::default(),
        overlay: Overlay::None,
        hold: 0,
        icons: StatusIcons::default(),
        battery: None,
        dot: false,
        source: crate::contract::DataSource::Live,
    }
}

#[test]
fn wake_constants_stay_unchanged_issue_190() {
    assert_eq!(WAKE_EVERY_S, 1800);
    assert_eq!(power::IDLE_S, 120);
}

#[test]
fn reset_lower_to_quote_from_meteogram_and_clothes() {
    let mut slot = SlotState {
        lower: LowerWidgetView::Meteogram,
    };
    assert!(slot.reset_lower_to_quote(LowerWidgetResetReason::Tap));
    assert_eq!(slot.lower, LowerWidgetView::Quote);
    slot.lower = LowerWidgetView::Clothes;
    assert!(slot.reset_lower_to_quote(LowerWidgetResetReason::TimerRefresh));
    assert!(!slot.reset_lower_to_quote(LowerWidgetResetReason::Boot));
}

#[test]
fn at_boot_keeps_lower_widget_on_quote() {
    let data = parse(&weather_body()).unwrap();
    let noon = crate::clock::to_unix(crate::clock::DateTime {
        date: TODAY,
        time: Time {
            hour: 10,
            minute: 0,
        },
        second: 0,
    });
    let h = Home::at_boot(
        &data,
        &crate::home::BootView {
            utc: crate::clock::from_unix(noon).unwrap(),
            last_good: noon,
            offline: false,
            dot: false,
            battery: None,
        },
    );
    assert_eq!(h.slot.lower, LowerWidgetView::Quote);
    assert_eq!(h.view(), SlotView::Quote);
}

#[test]
fn fetch_reset_on_timer_wake_in_memory() {
    let data = parse(&weather_body()).unwrap();
    let mut h = home(&data);
    h.slot.lower = LowerWidgetView::Meteogram;
    assert_eq!(
        h.reset_lower_widget_on_fetch(Wake::Timer),
        Some(LowerWidgetResetReason::TimerRefresh)
    );
    assert_eq!(h.view(), SlotView::Quote);
}

#[test]
fn reset_log_line_matches_spec() {
    assert_eq!(
        crate::slot::lower_widget_log_line(LowerWidgetResetReason::TimerRefresh),
        "nav: view quote (reason timer-refresh)"
    );
}

#[test]
fn nav_log_lines_for_clothes_and_meteogram() {
    use crate::slot::{NavChangeReason, NavView, nav_view_log};
    assert_eq!(
        nav_view_log(NavView::Clothes, NavChangeReason::Tap),
        "nav: view clothes (reason tap)"
    );
    assert_eq!(
        nav_view_log(NavView::Meteogram, NavChangeReason::NoDress),
        "nav: view meteogram (reason no-dress)"
    );
}

fn tap_chip(h: &mut Home<'_>, chip: crate::layout::Rect) -> bool {
    let (x, y) = chip.centre();
    h.tap(crate::input::Point { x, y }).is_some()
}

#[test]
fn weather_chip_selects_clothes_and_stays_there_issue_194() {
    let data = parse(&weather_body()).unwrap();
    assert!(data.dress.is_none());
    let mut h = home(&data);
    assert!(tap_chip(&mut h, WEATHER_BUTTON));
    assert_eq!(h.slot.lower, LowerWidgetView::Clothes);
    assert_eq!(h.view(), SlotView::Clothes);
    assert!(!tap_chip(&mut h, WEATHER_BUTTON), "active chip: no change");
    assert_eq!(h.slot.lower, LowerWidgetView::Clothes);
}

#[test]
fn meteogram_chip_selects_the_meteogram_issue_194() {
    let data = parse(&weather_body()).unwrap();
    let mut h = home(&data);
    assert!(tap_chip(&mut h, METEOGRAM_CHIP));
    assert_eq!(h.slot.lower, LowerWidgetView::Meteogram);
    assert_eq!(h.view(), SlotView::Weather);
    assert!(!tap_chip(&mut h, METEOGRAM_CHIP), "active chip: no change");
}

#[test]
fn each_chip_selects_its_view_from_any_view_issue_194() {
    let data = parse(&weather_body()).unwrap();
    let mut h = home(&data);
    for (chip, view) in [
        (WEATHER_BUTTON, SlotView::Clothes),
        (METEOGRAM_CHIP, SlotView::Weather),
        (QUOTE_CHIP, SlotView::Quote),
        (METEOGRAM_CHIP, SlotView::Weather),
        (WEATHER_BUTTON, SlotView::Clothes),
        (QUOTE_CHIP, SlotView::Quote),
    ] {
        assert!(tap_chip(&mut h, chip), "{chip:?}");
        assert_eq!(h.view(), view);
    }
    assert!(!tap_chip(&mut h, QUOTE_CHIP), "active chip: no change");
}

#[test]
fn meteogram_chip_without_hourly_weather_changes_nothing_issue_194() {
    let body = br#"{"v":1,"month":"2031-03","events":[],
"widgets":{"quote":{"text":"Invented.","author":"Invented"}},
"weather":{"now":{"temp":8,"icon":2}}}"#;
    let data = parse(body).unwrap();
    let mut h = home(&data);
    assert!(!tap_chip(&mut h, METEOGRAM_CHIP));
    assert_eq!(h.slot.lower, LowerWidgetView::Quote);
}

#[test]
fn quote_chip_tap_returns_to_quote_from_meteogram() {
    let data = parse(&weather_body()).unwrap();
    let mut h = home(&data);
    h.slot.lower = LowerWidgetView::Meteogram;
    assert!(tap_chip(&mut h, QUOTE_CHIP));
    assert_eq!(h.slot.lower, LowerWidgetView::Quote);
}

#[test]
fn weather_chip_opens_dress_from_the_meteogram() {
    let data = parse(&dress_weather_body()).unwrap();
    let mut h = home(&data);
    h.slot.lower = LowerWidgetView::Meteogram;
    assert!(tap_chip(&mut h, WEATHER_BUTTON));
    assert_eq!(h.slot.lower, LowerWidgetView::Clothes);
    assert_eq!(h.view(), SlotView::Clothes);
}

#[test]
fn weather_without_dress_falls_back_to_the_meteogram() {
    let mut slot = SlotState::default();
    assert!(slot.select_weather(false, true));
    assert_eq!(slot.lower, LowerWidgetView::Meteogram);
    assert!(!slot.select_weather(false, true), "already on the fallback");
    let mut none = SlotState::default();
    assert!(!none.select_weather(false, false));
    assert!(!none.select_meteogram(false));
    assert_eq!(none.lower, LowerWidgetView::Quote);
}

#[test]
fn meteogram_slot_tap_does_not_close_issue_203() {
    let data = parse(&weather_body()).unwrap();
    let mut h = home(&data);
    assert!(tap_chip(&mut h, METEOGRAM_CHIP));
    assert_eq!(h.view(), SlotView::Weather);
    let content = h.slot_content();
    let close = crate::layout::Rect::new(content.x + content.w - 88, content.y, 88, 88);
    assert!(!tap_chip(&mut h, close));
    assert_eq!(h.view(), SlotView::Weather);
    assert!(tap_chip(&mut h, QUOTE_CHIP));
    assert_eq!(h.slot.lower, LowerWidgetView::Quote);
    assert_eq!(h.view(), SlotView::Quote);
}

#[test]
fn timer_wake_fetch_always_repaints_issue_190() {
    let hash = Some(0xabcd_u64);
    assert!(needs_draw_after_fetch(
        BootAction::TouchOnly,
        Wake::Timer,
        hash,
        hash
    ));
    assert!(!needs_draw_after_fetch(
        BootAction::TouchOnly,
        Wake::Button,
        hash,
        hash
    ));
    assert!(needs_draw_after_fetch(
        BootAction::DrawCache,
        Wake::Timer,
        hash,
        hash
    ));
    assert!(needs_draw_after_fetch(
        BootAction::DrawCache,
        Wake::Timer,
        hash,
        Some(0xabcd_u64 + 1)
    ));
}
