//! Issue 190: the lower widget returns to the quote on tap or refresh.

use crate::contract::{Data, Time, parse};
use crate::home::Home;
use crate::layout::{QUOTE_CHIP, WEATHER_BUTTON};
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
        ..SlotState::default()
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

#[test]
fn weather_chip_cycles_clothes_before_meteogram_without_server_dress() {
    let data = parse(&weather_body()).unwrap();
    assert!(data.dress.is_none());
    let mut h = home(&data);
    let (x, y) = WEATHER_BUTTON.centre();
    h.tap(crate::input::Point { x, y }).unwrap();
    assert_eq!(h.slot.lower, LowerWidgetView::Clothes);
    assert_eq!(h.view(), SlotView::Clothes);
    h.tap(crate::input::Point { x, y }).unwrap();
    assert_eq!(h.slot.lower, LowerWidgetView::Meteogram);
    assert_eq!(h.view(), SlotView::Weather);
    h.tap(crate::input::Point { x, y }).unwrap();
    assert_eq!(h.slot.lower, LowerWidgetView::Quote);
    assert_eq!(h.view(), SlotView::Quote);
}

#[test]
fn quote_chip_tap_returns_to_quote_from_meteogram() {
    let data = parse(&weather_body()).unwrap();
    let mut h = home(&data);
    h.slot.lower = LowerWidgetView::Meteogram;
    let (qx, qy) = QUOTE_CHIP.centre();
    h.tap(crate::input::Point { x: qx, y: qy }).unwrap();
    assert_eq!(h.slot.lower, LowerWidgetView::Quote);
}

#[test]
fn weather_chip_opens_dress_before_meteogram() {
    let data = parse(&dress_weather_body()).unwrap();
    let mut h = home(&data);
    let (x, y) = WEATHER_BUTTON.centre();
    h.tap(crate::input::Point { x, y }).unwrap();
    assert_eq!(h.slot.lower, LowerWidgetView::Clothes);
    assert_eq!(h.view(), SlotView::Clothes);
    h.tap(crate::input::Point { x, y }).unwrap();
    assert_eq!(h.slot.lower, LowerWidgetView::Meteogram);
    assert_eq!(h.view(), SlotView::Weather);
}

#[test]
fn tap_close_and_weather_toggle_return_to_quote() {
    let data = parse(&weather_body()).unwrap();
    let mut h = home(&data);
    let (x, y) = WEATHER_BUTTON.centre();
    assert!(h.tap(crate::input::Point { x, y }).is_some());
    assert_eq!(h.slot.lower, LowerWidgetView::Clothes);
    assert_eq!(h.view(), SlotView::Clothes);
    h.tap(crate::input::Point { x, y }).unwrap();
    assert_eq!(h.slot.lower, LowerWidgetView::Meteogram);
    assert_eq!(h.view(), SlotView::Weather);
    let content = h.slot_content();
    let close = crate::layout::Rect::new(content.x + content.w - 88, content.y, 88, 88);
    let (cx, cy) = close.centre();
    h.tap(crate::input::Point { x: cx, y: cy }).unwrap();
    assert_eq!(h.slot.lower, LowerWidgetView::Quote);
    assert_eq!(h.view(), SlotView::Quote);
    h.slot.lower = LowerWidgetView::Meteogram;
    let (wx, wy) = WEATHER_BUTTON.centre();
    h.tap(crate::input::Point { x: wx, y: wy }).unwrap();
    assert_eq!(h.slot.lower, LowerWidgetView::Quote);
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
