use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::{GridTarget, MonthGridView, cell_centre, grid_hit};
use crate::contract::{Date, Month};
use crate::framebuffer::FrameBuffer;
use crate::layout::{Rect, TODAY_BUTTON};
use crate::text::{FontId, has_glyph};

const NOV: Month = Month {
    year: 2026,
    month: 11,
};

const DEC: Month = Month {
    year: 2026,
    month: 12,
};

fn d(day: u8) -> Date {
    Date {
        year: 2026,
        month: 11,
        day,
    }
}

fn view() -> MonthGridView {
    MonthGridView::new(NOV, d(10), d(10))
}

#[test]
fn cell_centres_follow_the_monday_first_grid() {
    // 1 November 2026 is a Sunday: last column of the first row.
    assert_eq!(cell_centre(NOV, 1), Some((28 + 6 * 89 + 44, 320 + 76)));
    assert_eq!(cell_centre(NOV, 2), Some((28 + 44, 320 + 152 + 76)));
    assert_eq!(cell_centre(NOV, 30), Some((28 + 44, 320 + 5 * 152 + 76)));
    assert_eq!(cell_centre(NOV, 0), None);
    assert_eq!(cell_centre(NOV, 31), None);
}

#[test]
fn grid_hit_finds_the_day_under_the_point() {
    for day in 1..=30 {
        let (x, y) = cell_centre(NOV, day).unwrap();
        assert_eq!(grid_hit(NOV, x, y), Some(d(day)));
        assert_eq!(
            grid_hit(NOV, x - 44, y - 76),
            Some(d(day)),
            "top-left of the cell"
        );
        assert_eq!(
            grid_hit(NOV, x + 44, y + 75),
            Some(d(day)),
            "bottom-right of the cell"
        );
    }
}

#[test]
fn grid_hit_ignores_empty_cells_and_outside_points() {
    assert_eq!(
        grid_hit(NOV, 28 + 10, 320 + 10),
        None,
        "Monday before the 1st"
    );
    assert_eq!(
        grid_hit(NOV, 28 + 89 + 10, 320 + 5 * 152 + 10),
        None,
        "after the 30th"
    );
    assert_eq!(grid_hit(NOV, 27, 400), None);
    assert_eq!(grid_hit(NOV, 28 + 7 * 89, 400), None);
    assert_eq!(grid_hit(NOV, 100, 319), None);
    assert_eq!(grid_hit(NOV, 100, 320 + 6 * 152), None);
    let feb = Month {
        year: 2027,
        month: 2,
    };
    assert_eq!(grid_hit(feb, 100, 320 + 4 * 152 + 10), None, "only 4 rows");
}

#[test]
fn hit_finds_buttons_and_days() {
    let v = view();
    assert_eq!(v.hit(28, 134), Some(GridTarget::PrevMonth));
    assert_eq!(v.hit(651, 221), Some(GridTarget::NextMonth));
    assert_eq!(v.hit(300, 170), None, "month title is not a target");
    assert_eq!(v.hit(300, 280), None, "weekday header is not a target");
    let (x, y) = cell_centre(NOV, 17).unwrap();
    assert_eq!(v.hit(x, y), Some(GridTarget::Day(d(17))));
}

#[test]
fn hidden_month_buttons_are_not_targets() {
    let v = MonthGridView {
        has_prev: false,
        has_next: false,
        ..view()
    };
    assert_eq!(v.hit(50, 150), None);
    assert_eq!(v.hit(600, 150), None);
}

fn drawn(v: MonthGridView) -> FrameBuffer<alloc::boxed::Box<[u8]>> {
    let mut fb = FrameBuffer::new_boxed();
    v.draw(&mut fb);
    fb
}

fn px(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, x: i32, y: i32) -> Option<Gray4> {
    fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?)
}

#[test]
fn today_is_a_black_disc_and_selected_a_ring() {
    let fb = drawn(MonthGridView::new(NOV, d(10), d(19)));
    let (tx, ty) = cell_centre(NOV, 10).unwrap();
    assert_eq!(
        px(&fb, tx - 40, ty),
        Some(Gray4::BLACK),
        "inside the today disc"
    );
    let (sx, sy) = cell_centre(NOV, 19).unwrap();
    assert_eq!(px(&fb, sx - 41, sy), Some(Gray4::BLACK), "on the 6 px ring");
    assert_eq!(px(&fb, sx - 30, sy), Some(Gray4::WHITE), "inside the ring");
    let (ox, oy) = cell_centre(NOV, 11).unwrap();
    assert_eq!(
        px(&fb, ox - 40, oy),
        Some(Gray4::WHITE),
        "other days have no mark"
    );
}

/// True when any pixel of the Today button area is not white.
fn button_painted(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>) -> bool {
    let r = TODAY_BUTTON;
    (r.y..r.y + r.h).any(|y| (r.x..r.x + r.w).any(|x| px(fb, x, y) != Some(Gray4::WHITE)))
}

/// True when the mid-row of the button has white ink (text holes in a filled button).
fn button_has_white_ink(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>) -> bool {
    let r = TODAY_BUTTON;
    (r.x..r.x + r.w).any(|x| px(fb, x, r.y + r.h / 2) == Some(Gray4::WHITE))
}

/// True when the mid-row has black ink inside the frame (idle label).
fn button_has_black_ink(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>) -> bool {
    let r = TODAY_BUTTON;
    (r.x + 8..r.x + r.w - 8).any(|x| px(fb, x, r.y + r.h / 2) == Some(Gray4::BLACK))
}

fn assert_active_today_button(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>) {
    assert_eq!(px(fb, 100, 1290), Some(Gray4::BLACK), "filled");
    assert_eq!(px(fb, 28, 1330), Some(Gray4::BLACK), "frame");
    assert!(button_has_white_ink(fb), "white text");
}

#[test]
fn today_button_is_idle_frame_when_today_is_selected_on_current_month() {
    let fb = drawn(view());
    assert!(button_painted(&fb), "always drawn");
    assert_eq!(px(&fb, 28, 1330), Some(Gray4::BLACK), "4 px frame");
    assert_eq!(
        px(&fb, 100, 1290),
        Some(Gray4::WHITE),
        "no fill inside the frame"
    );
    assert!(button_has_black_ink(&fb), "black label");
    assert!(!view().today_button_active());
}

#[test]
fn today_button_is_active_when_today_is_selected_on_another_month() {
    let away = MonthGridView::new(DEC, d(10), d(10));
    let fb = drawn(away);
    assert_active_today_button(&fb);
    assert!(away.today_button_active());
}

#[test]
fn today_button_is_active_when_another_day_is_selected() {
    let other = MonthGridView::new(NOV, d(10), d(3));
    let fb = drawn(other);
    assert_active_today_button(&fb);
    assert!(other.today_button_active());
}

#[test]
fn today_button_is_always_a_tap_target() {
    assert_eq!(view().hit(300, 1300), Some(GridTarget::Today), "idle");
    let away = MonthGridView::new(DEC, d(10), d(10));
    assert_eq!(
        away.hit(300, 1300),
        Some(GridTarget::Today),
        "today selected, other month"
    );
    let other = MonthGridView::new(NOV, d(10), d(3));
    assert_eq!(other.hit(300, 1300), Some(GridTarget::Today));
    assert_eq!(other.hit(651, 1379), Some(GridTarget::Today));
}

#[test]
fn hidden_buttons_are_not_drawn() {
    let fb = drawn(MonthGridView {
        has_prev: false,
        ..view()
    });
    assert_eq!(px(&fb, 28, 170), Some(Gray4::WHITE));
    assert_eq!(px(&fb, 564, 170), Some(Gray4::BLACK));
}

fn darkest_ink(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, r: Rect) -> u8 {
    let mut best = 15u8;
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let Some(c) = px(fb, x, y) else {
                continue;
            };
            if c != Gray4::WHITE {
                best = best.min(c.luma());
            }
        }
    }
    best
}

fn darkest_around_day(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, month: Month, day: u8) -> u8 {
    let (cx, cy) = cell_centre(month, day).unwrap();
    darkest_ink(fb, Rect::new(cx - 30, cy - 30, 60, 60))
}

#[test]
fn weekend_day_numbers_are_black_for_readability() {
    let fb = drawn(MonthGridView::new(NOV, d(2), d(2)));
    assert_eq!(darkest_around_day(&fb, NOV, 7), 0, "Saturday 7 is black");
    assert_eq!(darkest_around_day(&fb, NOV, 5), 0, "Thursday 5 is black");
}

fn ink_box(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, area: Rect) -> Option<(i32, i32, i32, i32)> {
    let mut b = None;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let Some(c) = px(fb, x, y) else {
                continue;
            };
            if c != Gray4::WHITE {
                b = Some(b.map_or(
                    (x, y, x, y),
                    |(min_x, min_y, max_x, max_y): (i32, i32, i32, i32)| {
                        (min_x.min(x), min_y.min(y), max_x.max(x), max_y.max(y))
                    },
                ));
            }
        }
    }
    b
}

#[test]
fn weekday_header_letters_fit_each_column_and_weekdays_row() {
    use crate::layout::{CELL_W, GRID_X, WEEKDAYS};
    const SCAN_W: i32 = CELL_W - 5;
    let fb = drawn(view());
    for col in 0..7 {
        let col_x = GRID_X + col * CELL_W;
        let cx = col_x + CELL_W / 2;
        let scan = Rect::new(cx - SCAN_W / 2, WEEKDAYS.y, SCAN_W, WEEKDAYS.h);
        let Some((min_x, min_y, max_x, max_y)) = ink_box(&fb, scan) else {
            panic!("column {col} has no weekday ink");
        };
        assert!(
            min_x >= col_x,
            "column {col} ink starts at {min_x}, left edge is {col_x}"
        );
        assert!(
            max_x < col_x + CELL_W,
            "column {col} ink ends at {max_x}, right edge is {}",
            col_x + CELL_W
        );
        assert!(min_y >= WEEKDAYS.y, "column {col} ink top {min_y}");
        assert!(
            max_y < WEEKDAYS.y + WEEKDAYS.h,
            "column {col} ink bottom {max_y}"
        );
        assert_eq!(darkest_ink(&fb, scan), 0, "column {col} must be black");
    }
}

#[test]
fn weekday_header_letters_are_black() {
    let fb = drawn(view());
    let (_, cy) = crate::layout::WEEKDAYS.centre();
    let x = crate::layout::WEEKDAYS.x + crate::layout::CELL_W / 2;
    let band = Rect::new(x - 24, cy - 24, 48, 48);
    assert_eq!(
        darkest_ink(&fb, band),
        0,
        "weekday letter P must be black, not light grey"
    );
}

#[test]
fn every_drawn_text_has_glyphs() {
    for month in 1..=12 {
        let name = crate::calendar::month_name(Month { year: 2026, month });
        assert!(
            name.chars().all(|c| has_glyph(FontId::MonthTitle, c)),
            "{name}"
        );
    }
    assert!("Dziś".chars().all(|c| has_glyph(FontId::ButtonToday, c)));
    assert!("PWŚCSN".chars().all(|c| has_glyph(FontId::Weekday, c)));
    assert!(
        "0123456789"
            .chars()
            .all(|c| has_glyph(FontId::Day, c) && has_glyph(FontId::DayToday, c))
    );
}
