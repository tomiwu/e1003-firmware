//! Gate 1: golden PNGs of the v6 screen states from invented fixtures, and the tap script
//! residue test.

use e1003_core::contract::{Data, Date, PayStatus, Time, parse};
use e1003_core::layout::{METEOGRAM_CHIP, QUOTE_CHIP, WEATHER_BUTTON};
use e1003_core::month_grid::cell_centre;
use e1003_core::payment_list as pl;

use crate::app::{App, Overlay, Refresh, Tap};
use crate::assert_snapshot;
use crate::panel::{Panel, run_script};

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};
const NOW: Time = Time {
    hour: 10,
    minute: 30,
};

fn fixture(name: &str) -> Data {
    let path = format!("{}/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let body = std::fs::read(&path).unwrap();
    parse(&body).unwrap()
}

fn app(name: &str) -> App {
    App::new(fixture(name), TODAY, NOW)
}

fn day_tap(day: u8) -> Tap {
    let (x, y) = cell_centre(TODAY.month(), day).unwrap();
    Tap::at(x, y)
}

const WEATHER: Tap = {
    let (x, y) = WEATHER_BUTTON.centre();
    Tap::at(x, y)
};
const METEOGRAM: Tap = {
    let (x, y) = METEOGRAM_CHIP.centre();
    Tap::at(x, y)
};
const QUOTE: Tap = {
    let (x, y) = QUOTE_CHIP.centre();
    Tap::at(x, y)
};
const INFO: Tap = {
    let slot = e1003_core::layout::slot_content_rect(
        e1003_core::layout::right_column_layout(0, false).lower,
    );
    Tap::at(slot.x + 200, slot.y + slot.h - 40)
};
const SLOT_CARD: Tap = Tap::at(1500, 1050);
const TODAY_BUTTON: Tap = Tap::at(340, 1330);
const FIRST_ROW: Tap = Tap::at(1000, 226 + 66);
const BACK: Tap = Tap::at(750, 170);

fn snapshot(name: &str, app: &App) {
    assert_snapshot(name, &app.scene().render());
}

fn after(mut app: App, taps: &[Tap]) -> App {
    for tap in taps {
        assert!(app.tap(*tap).is_some(), "the tap {tap:?} did nothing");
    }
    app
}

#[test]
fn state_01_default_without_payment() {
    snapshot("v6_01_default_no_payment", &app("default"));
}

#[test]
fn state_01b_no_payment_fixture_full_month() {
    snapshot("v6_01b_no_payment", &app("no-payment"));
}

#[test]
fn state_02_payment_due_keeps_quote_in_slot() {
    snapshot("v6_02_pending_qr", &app("payment-due"));
}

#[test]
fn state_02b_test_payment_without_qr() {
    snapshot("v6_02b_test_payment_no_qr", &app("payment-test"));
    let list = after(app("payment-test"), &[SLOT_CARD]);
    assert_eq!(list.overlay, Overlay::List { page: 0 });
    snapshot("v6_07d_test_payment_list", &list);
}

#[test]
fn state_03_payment_preview() {
    snapshot("v6_03_payment_preview", &app("payment-preview"));
}

#[test]
fn state_04_weather_in_slot() {
    snapshot(
        "v6_04_weather_in_slot",
        &after(app("default"), &[METEOGRAM]),
    );
}

/// Variant B (#194): the weather chip opens the clothes view; only that chip is framed.
#[test]
fn state_04b_clothes_from_the_weather_chip() {
    snapshot("v6_04b_clothes_in_slot", &after(app("default"), &[WEATHER]));
}

/// Variant B (#194): each status-bar chip selects its view; a tap on the framed chip does
/// nothing.
#[test]
fn status_bar_chips_select_quote_clothes_and_meteogram() {
    let mut a = app("default");
    assert!(a.tap(QUOTE).is_none(), "the quote is already on");
    assert!(a.tap(WEATHER).is_some());
    assert!(a.tap(WEATHER).is_none(), "the clothes view is already on");
    assert!(a.tap(METEOGRAM).is_some());
    assert!(a.tap(METEOGRAM).is_none(), "the meteogram is already on");
    assert!(a.tap(QUOTE).is_some());
    assert_eq!(
        a.scene().render().bytes(),
        app("default").scene().render().bytes()
    );
}

#[test]
fn state_05_slot_states_with_6_events() {
    snapshot("v6_05_six_events", &app("six-events"));
}

#[test]
fn state_05b_dense_day_on_one_page() {
    snapshot("v6_05b_dense_day", &app("dense-day"));
}

#[test]
fn state_05c_dense_day_clothes_view() {
    snapshot(
        "v6_05c_dense_day_clothes",
        &after(app("dense-day"), &[WEATHER]),
    );
}

#[test]
fn state_05d_dense_titles_fill_the_list() {
    snapshot("v6_05d_dense_titles", &app("dense-titles"));
    snapshot(
        "v6_05e_long_titles_two_lines",
        &after(app("dense-titles"), &[day_tap(11)]),
    );
}

#[test]
fn state_05f_cancelled_events_by_style() {
    snapshot("v6_05f_cancelled_events", &app("cancelled-events"));
}

/// #204: two all-day events with long titles use one row each; no title is cut.
#[test]
fn state_05g_two_all_day_events_one_row_each() {
    snapshot("v6_05g_two_all_day", &app("two-all-day"));
}

/// #221: the exam badge before the title, on timed, shared, cancelled and all-day rows.
#[test]
fn state_05h_exam_badge() {
    snapshot("v6_05h_exam_badge", &app("exam-events"));
}

#[test]
fn state_06_quote_unchanged_after_slot_info_tap() {
    let mut a = app("default");
    assert!(a.tap(INFO).is_none());
    snapshot("v6_06_bio_in_slot", &a);
}

#[test]
fn state_07_payment_list() {
    snapshot(
        "v6_07_payment_list",
        &after(app("payment-slot-qr"), &[SLOT_CARD]),
    );
}

#[test]
fn state_07b_other_day_selected() {
    snapshot("v6_07b_other_day", &after(app("default"), &[day_tap(12)]));
}

#[test]
fn state_07c_payment_qr() {
    let shown = after(app("payment-slot-qr"), &[SLOT_CARD, FIRST_ROW]);
    assert_eq!(shown.overlay, Overlay::Card { index: 0 });
    snapshot("v6_07c_payment_qr", &shown);
}

fn assert_clean(script: &[Tap], fixture_name: &str) -> Vec<Option<Refresh>> {
    let (start, steps) = run_script(app(fixture_name), script);
    assert!(start.is_clean());
    for (i, step) in steps.iter().enumerate() {
        assert!(
            step.is_clean(),
            "step {i}: residue differs from the full render"
        );
    }
    steps.into_iter().map(|s| s.refresh).collect()
}

#[test]
fn day_change_by_touch_leaves_no_residue() {
    let refreshes = assert_clean(&[day_tap(12), TODAY_BUTTON], "default");
    assert!(matches!(refreshes[0], Some(Refresh::Partial(_))));
    assert!(matches!(refreshes[1], Some(Refresh::Partial(_))));
}

#[test]
fn tap_script_writes_a_snapshot_after_each_step() {
    let (start, steps) = run_script(app("default"), &[day_tap(12), TODAY_BUTTON]);
    assert_snapshot("v6_script_0_today", &start.panel);
    assert_snapshot("v6_script_1_other_day", &steps[0].panel);
    assert_snapshot("v6_script_2_back_to_today", &steps[1].panel);
}

#[test]
fn a_partial_that_misses_the_today_button_leaves_a_frame() {
    let mut other = app("default");
    let mut panel = Panel::new();
    panel.show(other.scene().render(), &Refresh::Full);
    let Some(Refresh::Partial(areas)) = other.tap(day_tap(12)) else {
        panic!("a day change is a partial refresh");
    };
    let button = crate::app::area(e1003_core::layout::TODAY_BUTTON);
    let without: Vec<_> = areas.into_iter().filter(|a| *a != button).collect();
    panel.show(other.scene().render(), &Refresh::Partial(without));
    assert_ne!(panel.shown().bytes(), other.scene().render().bytes());
}

#[test]
fn every_view_change_leaves_no_residue() {
    let script = [
        WEATHER,
        METEOGRAM,
        WEATHER,
        QUOTE,
        METEOGRAM,
        QUOTE,
        INFO,
        day_tap(12),
        Tap::at(1500, 700),
        day_tap(14),
        TODAY_BUTTON,
        Tap::at(600, 178),
        Tap::at(100, 178),
        TODAY_BUTTON,
    ];
    let refreshes = assert_clean(&script, "default");
    assert!(refreshes.iter().filter(|r| r.is_some()).count() >= 7);
}

#[test]
fn list_and_card_leave_no_residue_and_the_exit_is_full() {
    let script = [SLOT_CARD, FIRST_ROW, BACK, BACK];
    let refreshes = assert_clean(&script, "payment-slot-qr");
    assert!(matches!(refreshes[0], Some(Refresh::Partial(_))));
    assert!(matches!(refreshes[1], Some(Refresh::Partial(_))));
    assert!(matches!(refreshes[2], Some(Refresh::Partial(_))));
    assert_eq!(refreshes[3], Some(Refresh::Full));
}

#[test]
fn dense_day_has_no_pager_target() {
    let script = [Tap::at(1500, 840), Tap::at(900, 840)];
    let refreshes = assert_clean(&script, "dense-day");
    assert!(refreshes.iter().all(Option::is_none));
}

#[test]
fn the_sixth_partial_in_a_row_is_full() {
    let mut taps = Vec::new();
    for _ in 0..3 {
        taps.extend([day_tap(12), day_tap(13)]);
    }
    let refreshes = assert_clean(&taps, "default");
    assert_eq!(refreshes[5], Some(Refresh::Full));
    assert!(matches!(refreshes[4], Some(Refresh::Partial(_))));
}

#[test]
fn skip_and_hold_change_the_payment_state() {
    let mut a = app("payment-slot-qr");
    assert!(a.tap(Tap::at(1200, 1000)).is_some());
    let paid = Tap::at(1400, 1300);
    assert!(
        a.tap(Tap::at(paid.x, paid.y)).is_none(),
        "a short tap does not pay"
    );
    assert!(a.tap(Tap::hold(paid.x, paid.y, 1000)).is_some() || a.overlay != Overlay::None);
    let status = |a: &App| {
        let items = a.data.widgets.as_ref().unwrap().payments.as_ref().unwrap();
        items.iter().map(|p| p.status).collect::<Vec<_>>()
    };
    assert!(status(&a).contains(&PayStatus::Paid) || status(&a).contains(&PayStatus::Skipped));
}

#[test]
fn card_buttons_update_the_list() {
    let mut a = after(app("payment-slot-qr"), &[SLOT_CARD, FIRST_ROW]);
    assert!(a.tap(Tap::at(860, 1300)).is_some());
    assert_eq!(a.overlay, Overlay::List { page: 0 });
    let list = pl::ordered(
        a.data.widgets.as_ref().unwrap().payments.as_ref().unwrap(),
        TODAY,
    );
    assert_eq!(
        list.len(),
        2,
        "3 open payments, 1 skipped; paid rows are not listed"
    );
}

#[test]
fn taps_on_nothing_do_nothing() {
    let mut a = app("default");
    assert!(a.tap(Tap::at(5, 600)).is_none());
    assert!(a.tap(TODAY_BUTTON).is_none());
    let mut list = after(app("payment-slot-qr"), &[SLOT_CARD]);
    assert!(list.tap(Tap::at(1000, 100)).is_none());
}
