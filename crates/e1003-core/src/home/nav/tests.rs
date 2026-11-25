use super::*;
use alloc::boxed::Box;

use crate::contract::{Data, Time, parse};
use crate::framebuffer::{FrameBuffer, damage_in_all};
use crate::layout::{METEOGRAM_CHIP, QUOTE_CHIP, WEATHER_BUTTON};
use crate::refresh_policy::{
    LocalTime, RefreshCounters, RefreshMode, RefreshPlan, RefreshReason, tap_plan,
};
use crate::slot::{SlotState, SlotView};
use crate::status::StatusIcons;
use crate::status::chips;

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};
const OTHER: Date = Date {
    year: 2031,
    month: 3,
    day: 12,
};

fn body(quote: bool, weather: bool, events: usize) -> Vec<u8> {
    let list: Vec<alloc::string::String> = (0..events)
        .map(|i| {
            alloc::format!(
                r#"{{"date":"2031-03-10","start":"{:02}:00","title":"Invented {i}","child":"M"}}"#,
                8 + i
            )
        })
        .collect();
    let quote = if quote {
        r#","quote":{"text":"Invented text.","author":"Invented Author","bio":"Invented bio."}"#
    } else {
        ""
    };
    let weather = if weather {
        r#","weather":{"now":{"temp":7,"icon":61},"hourly":[{"time":"10:00","temp":7,"precip":0.0,"icon":2},{"time":"11:00","temp":8,"precip":0.5,"icon":61}]}"#
    } else {
        ""
    };
    alloc::format!(
        r#"{{"v":1,"month":"2031-03","events":[{}]{quote}{weather}}}"#,
        list.join(",")
    )
    .into_bytes()
}

fn data(quote: bool, weather: bool, events: usize) -> Data {
    parse(&body(quote, weather, events)).unwrap()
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

fn tap_at(h: &mut Home<'_>, r: Rect) -> Option<Change> {
    let (x, y) = r.centre();
    h.tap(Point { x, y })
}

fn areas(c: &Change) -> Vec<Area> {
    c.rects.iter().copied().map(area).collect()
}

#[test]
fn tap_on_another_day_selects_it_and_repaints_the_two_cells() {
    let d = data(false, false, 1);
    let mut h = home(&d);
    let cell12 = grid_cell(&h, OTHER).unwrap();
    let change = tap_at(&mut h, cell12).unwrap();
    assert_eq!(h.selected, OTHER);
    assert!(!h.is_main());
    assert_eq!(change.press, Some(cell12));
    for r in [
        LIST_AREA,
        TODAY_BUTTON,
        cell12,
        grid_cell(&h, TODAY).unwrap(),
    ] {
        assert!(change.rects.contains(&r));
    }
}

#[test]
fn today_button_returns_from_another_day() {
    let d = data(false, false, 1);
    let mut h = home(&d);
    let cell12 = grid_cell(&h, OTHER).unwrap();
    tap_at(&mut h, cell12).unwrap();
    let back = tap_at(&mut h, TODAY_BUTTON).unwrap();
    assert!(h.is_main());
    assert_eq!(back.press, Some(TODAY_BUTTON));
    assert!(back.rects.contains(&cell12));
}

#[test]
fn tap_on_the_selected_day_and_on_today_when_on_today_change_nothing() {
    let d = data(false, false, 1);
    let mut h = home(&d);
    let today_cell = grid_cell(&h, TODAY).unwrap();
    assert_eq!(tap_at(&mut h, today_cell), None);
    assert_eq!(tap_at(&mut h, TODAY_BUTTON), None);
    assert_eq!(h.view_state(), h.main_view());
}

#[test]
fn month_buttons_change_the_month_and_repaint_the_left_column() {
    let d = data(false, false, 0);
    let mut h = home(&d);
    let next = tap_at(&mut h, MONTH_NEXT).unwrap();
    assert_eq!(h.month.month, 4);
    assert_eq!(next.press, Some(MONTH_NEXT));
    assert_eq!(next.rects, vec![LEFT_COLUMN, LIST_AREA]);
    let prev = tap_at(&mut h, MONTH_PREV).unwrap();
    assert_eq!(h.month, TODAY.month());
    assert_eq!(prev.press, Some(MONTH_PREV));
    tap_at(&mut h, MONTH_PREV).unwrap();
    assert_eq!(h.month.month, 2);
}

#[test]
fn today_button_from_another_month_goes_back_to_today() {
    let d = data(false, false, 0);
    let mut h = home(&d);
    let other = grid_cell(&h, OTHER).unwrap();
    tap_at(&mut h, other).unwrap();
    tap_at(&mut h, MONTH_NEXT).unwrap();
    let back = tap_at(&mut h, TODAY_BUTTON).unwrap();
    assert!(h.is_main());
    assert_eq!(back.rects, vec![LEFT_COLUMN, LIST_AREA]);
}

#[test]
fn today_button_on_another_month_with_today_selected_goes_back() {
    let d = data(false, false, 0);
    let mut h = home(&d);
    tap_at(&mut h, MONTH_NEXT).unwrap();
    assert_eq!(h.month.month, 4);
    let back = tap_at(&mut h, TODAY_BUTTON).unwrap();
    assert!(h.is_main());
    assert_eq!(h.month, TODAY.month());
    assert_eq!(h.selected, TODAY);
    assert_eq!(back.rects, vec![LEFT_COLUMN, LIST_AREA]);
}

#[test]
fn day_of_another_month_cell_is_not_in_the_grid() {
    let d = data(false, false, 0);
    let h = home(&d);
    assert_eq!(grid_cell(&h, Date { month: 4, ..TODAY }), None);
}

#[test]
fn dense_day_has_no_pager_target() {
    let d = data(false, false, 12);
    let mut h = home(&d);
    for x in [l::RIGHT_X + 100, l::RIGHT_X + l::RIGHT_W - 100] {
        assert_eq!(tap_at(&mut h, Rect::new(x, 800, 1, 1)), None);
    }
}

#[test]
fn slot_quote_tap_on_author_row_changes_nothing() {
    let d = data(true, false, 0);
    let mut h = home(&d);
    assert_eq!(h.view(), SlotView::Quote);
    let content = h.slot_content();
    let row_y = content.y + content.h - 52;
    assert_eq!(
        h.tap(Point {
            x: h.slot_content().x + h.slot_content().w - 50,
            y: row_y
        }),
        None
    );
    assert_eq!(h.view(), SlotView::Quote);
    assert!(h.is_main());
}

#[test]
fn tap_on_the_quote_text_changes_nothing() {
    let d = data(true, false, 0);
    let mut h = home(&d);
    let area = h.slot_content();
    assert_eq!(
        h.tap(Point {
            x: area.x + 5,
            y: area.y + 5
        }),
        None
    );
}

#[test]
fn weather_button_opens_the_clothes_view() {
    let d = data(false, true, 0);
    let mut h = home(&d);
    let open = tap_at(&mut h, WEATHER_BUTTON).unwrap();
    assert_eq!(h.view(), SlotView::Clothes);
    assert_eq!(open.rects, chips::chip_and_slot_rects(slot_area(&h)));
    assert_eq!(open.press, None);
    let content = h.slot_content();
    assert_eq!(
        h.tap(Point {
            x: content.x + 5,
            y: content.y + 200
        }),
        None
    );
    assert_eq!(
        tap_at(&mut h, WEATHER_BUTTON),
        None,
        "weather is already on"
    );
}

#[test]
fn meteogram_chip_opens_the_chart_and_slot_tap_changes_nothing() {
    let d = data(false, true, 0);
    let mut h = home(&d);
    let chart = tap_at(&mut h, METEOGRAM_CHIP).unwrap();
    assert_eq!(h.view(), SlotView::Weather);
    assert_eq!(chart.rects, chips::chip_and_slot_rects(slot_area(&h)));
    let corner = Rect::new(
        h.slot_content().x + h.slot_content().w - 88,
        h.slot_content().y,
        88,
        88,
    );
    assert_eq!(tap_at(&mut h, corner), None);
    assert_eq!(h.view(), SlotView::Weather);
    tap_at(&mut h, QUOTE_CHIP).unwrap();
    assert!(h.is_main());
}

#[test]
fn payment_slot_taps_change_nothing_here() {
    let d = data(false, false, 0);
    let mut h = home(&d);
    assert_eq!(h.tap(Point { x: 5, y: 5 }), None);
}

#[test]
fn reset_view_returns_to_the_main_screen() {
    let d = data(true, true, 12);
    let mut h = home(&d);
    tap_at(&mut h, MONTH_NEXT).unwrap();
    h.slot.lower = crate::slot::LowerWidgetView::Meteogram;
    assert!(!h.is_main());
    h.reset_view();
    assert!(h.is_main());
}

#[test]
fn set_view_round_trips() {
    let d = data(false, false, 0);
    let mut h = home(&d);
    let other = grid_cell(&h, OTHER).unwrap();
    tap_at(&mut h, other).unwrap();
    let v = h.view_state();
    h.reset_view();
    h.set_view(v);
    assert_eq!(h.selected, OTHER);
}

#[test]
fn area_is_aligned_to_4_px_and_clipped() {
    let a = area(Rect::new(7, 10, 10, 5));
    assert_eq!((a.x, a.w, a.y, a.h), (4, 16, 10, 5));
    let full = area(Rect::new(-5, -5, 5000, 5000));
    assert_eq!((full.x, full.y), (0, 0));
    assert_eq!((full.w, full.h), (WIDTH, HEIGHT));
}

#[test]
fn rect_areas_are_inside_the_frame() {
    let d = data(false, false, 0);
    let mut h = home(&d);
    let other = grid_cell(&h, OTHER).unwrap();
    let c = tap_at(&mut h, other).unwrap();
    for a in areas(&c) {
        assert!(a.w > 0 && a.h > 0);
        assert!(usize::from(a.x) + usize::from(a.w) <= usize::from(WIDTH));
    }
}

#[test]
fn press_hash_differs_from_the_normal_hash() {
    assert_eq!(press_hash(7, None), 7);
    let a = press_hash(7, Some(TODAY_BUTTON));
    assert_ne!(a, 7);
    assert_ne!(a, press_hash(7, Some(MONTH_NEXT)));
}

fn assert_partial_blocks(rects: &[Rect], list: Rect) {
    assert!(rects.contains(&list));
    assert!(!rects.contains(&l::RIGHT_COLUMN_STACK));
    assert_eq!(rects.len(), 5, "three chips, list and lower widget");
}

#[test]
fn dense_day_weather_toggle_repaints_the_list_and_the_lower_widget() {
    let d = data(false, true, 10);
    let mut h = home(&d);
    let before_split = h.right_column_layout().split;
    assert_eq!(before_split, l::RightColumnSplit::Dense);
    let open = tap_at(&mut h, WEATHER_BUTTON).unwrap();
    let col = h.right_column_layout();
    assert_eq!(col.split, l::RightColumnSplit::Normal);
    let expected =
        chips::chip_slot_and_list_if_split_changed(before_split, col.list, col.lower, col.split);
    assert_eq!(open.rects, expected);
    assert_partial_blocks(&open.rects, col.list);
    tap_at(&mut h, METEOGRAM_CHIP).unwrap();
    assert_eq!(h.view(), SlotView::Weather);
    let quote_back = tap_at(&mut h, QUOTE_CHIP).unwrap();
    let after_col = h.right_column_layout();
    assert_eq!(after_col.split, l::RightColumnSplit::Dense);
    assert_partial_blocks(&quote_back.rects, after_col.list);
}

#[test]
fn day_tap_draws_the_two_cells_first() {
    let d = data(false, false, 1);
    let mut h = home(&d);
    let cell12 = grid_cell(&h, OTHER).unwrap();
    let old = grid_cell(&h, TODAY).unwrap();
    let change = tap_at(&mut h, cell12).unwrap();
    assert_eq!(change.first, vec![cell12, old]);
    assert!(!change.first.contains(&LIST_AREA));
    assert!(change.rects.contains(&LIST_AREA));
}

#[test]
fn today_button_draws_itself_and_the_cells_first() {
    let d = data(false, false, 1);
    let mut h = home(&d);
    let cell12 = grid_cell(&h, OTHER).unwrap();
    tap_at(&mut h, cell12).unwrap();
    let back = tap_at(&mut h, TODAY_BUTTON).unwrap();
    assert_eq!(back.first[0], TODAY_BUTTON);
    assert!(back.first.contains(&cell12));
    assert!(!back.first.contains(&LIST_AREA));
}

#[test]
fn month_arrow_draws_the_arrow_first_then_grid_and_list() {
    let d = data(false, false, 0);
    let mut h = home(&d);
    let next = tap_at(&mut h, MONTH_NEXT).unwrap();
    assert_eq!(next.first, vec![MONTH_NEXT]);
    assert_eq!(next.rects, vec![LEFT_COLUMN, LIST_AREA]);
    let prev = tap_at(&mut h, MONTH_PREV).unwrap();
    assert_eq!(prev.first, vec![MONTH_PREV]);
}

/// The plan of a tap as the firmware makes it: the row damage of `change` between `front`
/// and the frame of `after` (pressed control inverted), then `tap_plan`.
pub(super) fn plan_of(
    front: &FrameBuffer<Box<[u8]>>,
    after: &Home<'_>,
    change: &Change,
) -> RefreshPlan {
    let mut back = after.render();
    if let Some(press) = change.press {
        crate::home::invert(&mut back, press);
    }
    let regions: Vec<Area> = change
        .rects
        .iter()
        .chain(&change.press)
        .copied()
        .map(area)
        .collect();
    let first: Vec<Area> = change.first.iter().copied().map(area).collect();
    let reason = match change.action {
        Action::LeaveList => RefreshReason::LeavePaymentList,
        _ => RefreshReason::ViewChange,
    };
    let counters = RefreshCounters {
        partials: 0,
        last_init_day: Some(after.today),
        shown_hash: Some(1),
    };
    let now = LocalTime {
        date: after.today,
        hour: 10,
        minute: 30,
    };
    tap_plan(
        &damage_in_all(front, &back, &first),
        &damage_in_all(front, &back, &regions),
        &counters,
        reason,
        now,
        2,
    )
}

fn inside(a: Area, rects: &[Rect]) -> bool {
    rects
        .iter()
        .map(|r| area(*r))
        .any(|t| a.x >= t.x && a.y >= t.y && a.x + a.w <= t.x + t.w && a.y + a.h <= t.y + t.h)
}

/// Step 1 is DU inside the `tapped` rectangles; one or more steps with the `later` mode follow.
pub(super) fn assert_tapped_first(plan: &RefreshPlan, tapped: &[Rect], later: RefreshMode) {
    let du = plan
        .steps
        .iter()
        .take_while(|s| s.mode == RefreshMode::Du)
        .count();
    assert!(du > 0, "no DU step 1: {:?}", plan.steps);
    let (first, rest) = plan.steps.split_at(du);
    for s in first {
        assert!(inside(s.area, tapped), "{s:?} is outside the tapped area");
    }
    assert!(!rest.is_empty(), "no step 2: {:?}", plan.steps);
    assert!(rest.iter().all(|s| s.mode == later), "{rest:?}");
}

#[test]
fn day_tap_plan_is_du_on_the_cells_then_gc16_on_the_list() {
    let d = data(false, false, 1);
    let mut h = home(&d);
    let cells = [grid_cell(&h, OTHER).unwrap(), grid_cell(&h, TODAY).unwrap()];
    let front = h.render();
    let change = tap_at(&mut h, cells[0]).unwrap();
    let plan = plan_of(&front, &h, &change);
    assert_tapped_first(&plan, &cells, RefreshMode::Gc16);
    let step2 = [LIST_AREA, TODAY_BUTTON];
    let mut later = plan.steps.iter().filter(|s| s.mode != RefreshMode::Du);
    assert!(later.all(|s| inside(s.area, &step2)));
}

#[test]
fn today_button_plan_is_du_on_the_button_and_the_cells_first() {
    let d = data(false, false, 1);
    let mut h = home(&d);
    let cells = [grid_cell(&h, OTHER).unwrap(), grid_cell(&h, TODAY).unwrap()];
    tap_at(&mut h, cells[0]).unwrap();
    let front = h.render();
    let change = tap_at(&mut h, TODAY_BUTTON).unwrap();
    let plan = plan_of(&front, &h, &change);
    let tapped = [TODAY_BUTTON, cells[0], cells[1]];
    assert_tapped_first(&plan, &tapped, RefreshMode::Gc16);
}

#[test]
fn month_arrow_plan_is_du_on_the_arrow_then_gc16_on_grid_and_list() {
    let d = data(false, false, 1);
    for arrow in [MONTH_NEXT, MONTH_PREV] {
        let mut h = home(&d);
        let front = h.render();
        let change = tap_at(&mut h, arrow).unwrap();
        let plan = plan_of(&front, &h, &change);
        assert_tapped_first(&plan, &[arrow], RefreshMode::Gc16);
    }
}

#[test]
fn chip_plan_is_du_on_the_chips_then_gc16_on_the_slot() {
    let d = data(true, true, 1);
    let mut h = home(&d);
    let front = h.render();
    let change = tap_at(&mut h, WEATHER_BUTTON).unwrap();
    assert_eq!(change.first, chips::chip_rects().to_vec());
    let plan = plan_of(&front, &h, &change);
    let right = METEOGRAM_CHIP.x + METEOGRAM_CHIP.w;
    let row = Rect::new(
        QUOTE_CHIP.x,
        QUOTE_CHIP.y,
        right - QUOTE_CHIP.x,
        QUOTE_CHIP.h,
    );
    assert_tapped_first(&plan, &[row], RefreshMode::Gc16);
}
