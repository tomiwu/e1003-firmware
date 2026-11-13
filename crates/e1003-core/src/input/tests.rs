use super::*;
use crate::contract::{Date, Month};
use crate::layout;

const NOV: Month = Month {
    year: 2026,
    month: 11,
};

fn d(day: u8) -> Date {
    Date {
        year: 2026,
        month: 11,
        day,
    }
}

fn p(x: i32, y: i32) -> Point {
    Point { x, y }
}

fn routes() -> RouteInput {
    RouteInput {
        grid: MonthGridView::new(NOV, d(10), d(10)),
        slot: layout::right_column_layout(0, false).lower,
    }
}

#[test]
fn mirror_maps_and_rejects_off_panel_points() {
    let id = Mirror::default();
    assert_eq!(id.map(10, 20), Some(p(10, 20)));
    assert_eq!(id.map(1872, 0), None);
    assert_eq!(id.map(0, 1404), None);
    let flip = Mirror {
        swap_xy: false,
        flip_x: true,
        flip_y: true,
    };
    assert_eq!(flip.map(0, 0), Some(p(1871, 1403)));
    let swap = Mirror {
        swap_xy: true,
        flip_x: false,
        flip_y: true,
    };
    assert_eq!(swap.map(20, 10), Some(p(10, 1383)));
    assert_eq!(swap.map(1500, 10), None);
}

#[test]
fn one_tap_per_press() {
    let mut f = TouchFlow::default();
    assert_eq!(f.read(None, 0), None);
    assert_eq!(
        f.read(Some(p(1, 2)), 1000),
        Some(Tap {
            at: p(1, 2),
            t_ms: 1000
        })
    );
    // Finger held: no new tap.
    assert_eq!(f.read(Some(p(3, 4)), 1020), None);
    assert_eq!(f.read(None, 1100), None);
    assert!(f.read(Some(p(5, 6)), 2000).is_some());
}

#[test]
fn taps_in_the_debounce_time_are_dropped() {
    let mut f = TouchFlow::default();
    assert!(f.read(Some(p(1, 1)), 1000).is_some());
    f.read(None, 1010);
    assert_eq!(f.read(Some(p(1, 1)), 1000 + DEBOUNCE_MS - 1), None);
    f.read(None, 1200);
    assert!(f.read(Some(p(1, 1)), 1000 + DEBOUNCE_MS + 100).is_some());
}

#[test]
fn first_tap_during_refresh_is_kept_and_used_when_young() {
    let mut f = TouchFlow::default();
    f.refresh_started();
    assert!(f.busy());
    assert_eq!(f.read(Some(p(7, 8)), 5000), None);
    f.read(None, 5050);
    // A second tap during the same refresh is dropped.
    assert_eq!(f.read(Some(p(9, 9)), 5400), None);
    f.read(None, 5450);
    let tap = f.refresh_done(5000 + QUEUE_MAX_AGE_MS - 1);
    assert_eq!(
        tap,
        Some(Tap {
            at: p(7, 8),
            t_ms: 5000
        })
    );
    assert!(!f.busy());
    assert_eq!(f.refresh_done(9000), None);
}

#[test]
fn old_kept_tap_is_dropped() {
    let mut f = TouchFlow::default();
    f.refresh_started();
    f.read(Some(p(7, 8)), 5000);
    assert_eq!(f.refresh_done(5000 + QUEUE_MAX_AGE_MS), None);
    // After the refresh, taps go through at once.
    f.read(None, 7000);
    assert!(f.read(Some(p(1, 1)), 7100).is_some());
}

#[test]
fn time_wraps_without_panic() {
    let mut f = TouchFlow::default();
    assert!(f.read(Some(p(1, 1)), u32::MAX - 10).is_some());
    f.read(None, u32::MAX);
    assert_eq!(f.read(Some(p(1, 1)), 5), None);
    f.read(None, 10);
    assert!(f.read(Some(p(1, 1)), DEBOUNCE_MS + 10).is_some());
}

#[test]
fn route_reaches_grid_targets() {
    let r = routes();
    let (cx, cy) = layout::TODAY_BUTTON.centre();
    assert_eq!(
        route(&r, p(cx, cy)),
        Some(Target::Grid(GridTarget::Today)),
        "always a target, including when today is selected"
    );
    let away = RouteInput {
        grid: MonthGridView::new(NOV, d(10), d(3)),
        slot: layout::right_column_layout(0, false).lower,
    };
    assert_eq!(
        route(&away, p(cx, cy)),
        Some(Target::Grid(GridTarget::Today))
    );
    let (px, py) = layout::MONTH_PREV.centre();
    assert_eq!(
        route(&r, p(px, py)),
        Some(Target::Grid(GridTarget::PrevMonth))
    );
    // 2 November 2026 is the first cell of row 2.
    assert_eq!(
        route(&r, p(28 + 44, 320 + 152 + 76)),
        Some(Target::Grid(GridTarget::Day(d(2))))
    );
}

#[test]
fn route_has_no_day_list_pager() {
    let r = routes();
    for x in [716 + 10, 1276, 1836 - 10] {
        assert_eq!(route(&r, p(x, 800)), None, "old pager band at x {x}");
    }
}

#[test]
fn route_reaches_weather_and_slot() {
    let r = routes();
    let at = |rect: Rect| {
        let (x, y) = rect.centre();
        p(x, y)
    };
    assert_eq!(route(&r, at(layout::QUOTE_CHIP)), Some(Target::Quote));
    assert_eq!(route(&r, at(layout::WEATHER_BUTTON)), Some(Target::Weather));
    assert_eq!(
        route(&r, at(layout::METEOGRAM_CHIP)),
        Some(Target::Meteogram)
    );
    assert_eq!(route(&r, p(800, 1000)), Some(Target::Slot(p(800, 1000))));
    assert_eq!(route(&r, p(1835, 1387)), Some(Target::Slot(p(1835, 1387))));
    // Empty space: the day list area, and the gap left of the right column.
    assert_eq!(route(&r, p(1000, 400)), None);
    assert_eq!(route(&r, p(690, 1000)), None);
}

#[test]
fn hidden_month_button_is_not_a_target() {
    let mut r = routes();
    r.grid.has_prev = false;
    let (px, py) = layout::MONTH_PREV.centre();
    assert_eq!(route(&r, p(px, py)), None);
}

#[test]
fn touch_targets_are_at_least_88_px() {
    for rect in [
        crate::layout::QUOTE_CHIP,
        WEATHER_AREA,
        layout::METEOGRAM_CHIP,
        layout::right_column_layout(0, false).lower,
        layout::TODAY_BUTTON,
        layout::MONTH_PREV,
    ] {
        assert!(rect.w >= 88 && rect.h >= 88, "{rect:?}");
    }
}

#[test]
fn highlight_restores_after_three_seconds() {
    let a = Rect::new(0, 0, 88, 88);
    let b = Rect::new(100, 0, 88, 88);
    let mut h = Highlight::default();
    assert_eq!(h.press(a, 1000), None);
    assert_eq!(h.tick(1000 + INVERT_MS - 1), None);
    assert_eq!(h.tick(1000 + INVERT_MS), Some(a));
    assert_eq!(h.tick(9000), None);
    assert_eq!(h.press(a, 10_000), None);
    // Same target again: nothing to restore; another target: restore the old one first.
    assert_eq!(h.press(a, 10_500), None);
    assert_eq!(h.press(b, 11_000), Some(a));
    assert_eq!(h.tick(11_000 + INVERT_MS), Some(b));
}

#[test]
fn buttons_map_to_actions() {
    assert_eq!(button_action(Button::Refresh), Some(ButtonAction::Refresh));
    assert_eq!(
        button_action(Button::Home),
        Some(ButtonAction::TodayAndFetch)
    );
    assert_eq!(button_action(Button::Third), None);
}

#[test]
fn button_edge_fires_once_per_press_with_debounce() {
    let mut b = ButtonEdge::default();
    assert!(!b.read(false, 0));
    assert!(b.read(true, 1000));
    assert!(!b.read(true, 1010));
    assert!(!b.read(false, 1020));
    // Bounce: a new low edge inside the debounce time.
    assert!(!b.read(true, 1030));
    b.read(false, 1100);
    assert!(b.read(true, 1000 + DEBOUNCE_MS));
}

#[test]
fn refresh_hold_short_press_is_refresh() {
    let mut h = RefreshHold::default();
    assert_eq!(h.read(false, 0), None);
    assert_eq!(h.read(true, 1_000), None);
    assert_eq!(h.read(true, 1_500), None);
    assert_eq!(h.read(false, 1_500), Some(ButtonAction::Refresh));
}

#[test]
fn refresh_hold_three_seconds_is_force_ota() {
    let mut h = RefreshHold::default();
    assert_eq!(h.read(true, 2_000), None);
    assert_eq!(h.read(true, 2_000 + FORCE_OTA_MS - 1), None);
    assert_eq!(
        h.read(true, 2_000 + FORCE_OTA_MS),
        Some(ButtonAction::ForceOta)
    );
    // One long press: no second ForceOta, and no Refresh on release.
    assert_eq!(h.read(true, 2_000 + FORCE_OTA_MS + 100), None);
    assert_eq!(h.read(false, 6_000), None);
}

#[test]
fn refresh_hold_ignores_bounce_inside_debounce() {
    let mut h = RefreshHold::default();
    assert_eq!(h.read(true, 1_000), None);
    assert_eq!(h.read(false, 1_100), Some(ButtonAction::Refresh));
    // New low edge inside the debounce window: ignore, so release does nothing.
    assert_eq!(h.read(true, 1_000 + DEBOUNCE_MS - 1), None);
    assert_eq!(h.read(false, 1_000 + DEBOUNCE_MS - 1), None);
    // After the debounce window a short press is Refresh again.
    assert_eq!(h.read(true, 1_000 + DEBOUNCE_MS), None);
    assert_eq!(
        h.read(false, 1_000 + DEBOUNCE_MS + 50),
        Some(ButtonAction::Refresh)
    );
}

#[test]
fn hold_needs_one_second_and_a_finger() {
    let hold = Hold::start(5_000);
    assert_eq!(hold.step(true, 5_000), HoldStep::Waiting(0));
    assert_eq!(hold.step(true, 5_500), HoldStep::Waiting(50));
    assert_eq!(hold.step(true, 5_000 + HOLD_MS - 1), HoldStep::Waiting(99));
    assert_eq!(hold.step(true, 5_000 + HOLD_MS), HoldStep::Done);
    assert_eq!(hold.step(false, 5_999), HoldStep::Released);
    assert_eq!(hold.step(false, 7_000), HoldStep::Released);
}
