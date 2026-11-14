use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::text::{Face, ROLES};

use super::status::{
    CANCEL_D, CANCELLED_INK, END_TIME_INK, ENDED_INK, TAG_INK, cancel_mark_centre, strike_y,
};
use super::*;

const DAY: Date = Date {
    year: 2031,
    month: 3,
    day: 4,
};

fn t(hour: u8, minute: u8) -> Time {
    Time { hour, minute }
}

fn timed(start: u8, title: &str, child: Child) -> Event {
    Event {
        date: DAY,
        start: Some(t(start, 0)),
        end: Some(t(start + 1, 0)),
        all_day: false,
        title: String::from(title),
        child,
        with: Vec::new(),
        location: None,
        exam: false,
    }
}

fn all_day(title: &str) -> Event {
    Event {
        start: None,
        end: None,
        all_day: true,
        ..timed(0, title, Child::T)
    }
}

fn view(events: &[Event], today: Date) -> DayListView<'_> {
    DayListView::new(DAY, today, t(10, 30), events)
}

/// Height of a timed row at the first step of the ladder.
const ROW_H: i32 = LADDER[0];
const LIST_ROOM: i32 = l::LIST_BOTTOM - l::LIST_TOP;

fn fit_of(step: i32, row_h: i32, all_day_h: i32, shown: usize, more: usize, free: i32) -> Fit {
    Fit {
        step,
        row_h,
        all_day_h,
        shown,
        more,
        free,
    }
}

#[test]
fn ladder_uses_four_row_heights() {
    assert_eq!(fit(0, 5, LIST_ROOM), fit_of(132, 132, 0, 5, 0, 188));
    assert_eq!(fit(0, 6, LIST_ROOM), fit_of(132, 132, 0, 6, 0, 56));
    assert_eq!(fit(0, 8, LIST_ROOM), fit_of(96, 106, 0, 8, 0, 0));
    assert_eq!(fit(0, 9, LIST_ROOM), fit_of(84, 94, 0, 9, 0, 2));
    assert_eq!(fit(1, 4, LIST_ROOM), fit_of(132, 132, 132, 4, 0, 188));
    assert_eq!(fit(1, 7, LIST_ROOM), fit_of(96, 106, 106, 7, 0, 0));
    assert_eq!(fit(1, 8, LIST_ROOM), fit_of(84, 94, 94, 8, 0, 2));
    assert_eq!(fit(0, 0, LIST_ROOM), fit_of(132, 132, 0, 0, 0, 848));
}

#[test]
fn rows_that_do_not_fit_at_the_smallest_step_give_a_more_row() {
    assert_eq!(fit(0, 12, LIST_ROOM), fit_of(72, 72, 0, 10, 2, 56));
    assert_eq!(fit(1, 9, LIST_ROOM), fit_of(84, 84, 84, 9, 0, 8));
    assert_eq!(fit(0, 10, LIST_ROOM), fit_of(84, 84, 0, 10, 0, 8));
    assert_eq!(
        fit(0, 3, 0),
        fit_of(72, 72, 0, 0, 3, 0),
        "no room: only the count"
    );
}

#[test]
fn free_room_goes_to_the_rows_of_a_dense_day() {
    for room in [l::LIST_DENSE_H, l::LIST_NORMAL_H] {
        let f = fit(1, 7, room);
        assert_eq!(f.step, 96, "{room}");
        assert_eq!(f.free, room - 8 * f.row_h, "{room}");
        assert!((0..=7).contains(&f.free), "{room}: {} px free", f.free);
        assert!(f.step < f.row_h && f.row_h <= LADDER[0], "{room}");
    }
    assert_eq!(fit(1, 7, l::LIST_DENSE_H).row_h, 119);
    assert_eq!(
        fit(1, 7, l::LIST_DENSE_H).log_line(),
        "day list: row 119 px, free 2 px"
    );
}

/// The rules of one fit in the default list room.
fn check_fit(all_day: usize, timed: usize) {
    let f = fit(all_day, timed, LIST_ROOM);
    let rows = f.shown + usize::from(f.more > 0);
    let used = f.all_day_h + i32::try_from(rows).unwrap() * f.row_h;
    assert!(used <= LIST_ROOM, "{all_day} {timed}");
    assert_eq!(f.free, (LIST_ROOM - used).max(0), "{all_day} {timed}");
    assert_eq!(f.shown + f.more, timed);
    assert!(f.more == 0 || f.row_h == 72, "+N only at the last step");
    assert!(f.step <= f.row_h && f.row_h <= LADDER[0]);
    let all_rows = i32::try_from(all_day + timed).unwrap();
    assert!(
        f.more > 0 || f.row_h == LADDER[0] || f.free < all_rows,
        "{all_day} {timed}: rows fill the room"
    );
    let slots = usize::try_from((LIST_ROOM - f.all_day_h) / 72).unwrap();
    assert!(f.more == 0 || rows == slots, "all rows that fit at 72 show");
    let total = timed + all_day;
    let visible = rows + all_day;
    assert!(visible >= total.min(8), "{all_day} {timed}");
}

#[test]
fn every_fit_stays_in_the_room_and_shows_all_it_can() {
    for all_day in 0usize..3 {
        for timed in 0..40 {
            check_fit(all_day, timed);
        }
    }
}

#[test]
fn rows_sort_by_start_and_keep_only_the_day() {
    let mut other = timed(7, "x", Child::M);
    other.date = Date { day: 5, ..DAY };
    let events = vec![
        timed(12, "b", Child::A),
        other,
        all_day("c"),
        timed(8, "a", Child::M),
    ];
    let v = view(&events, DAY);
    let (a, tm) = v.rows();
    assert_eq!(a.len(), 1);
    let titles: Vec<&str> = tm.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, vec!["a", "b"]);
}

#[test]
fn now_needs_today_and_start_before_end() {
    let events = vec![timed(10, "now", Child::A), timed(11, "later", Child::A)];
    let v = view(&events, DAY);
    assert!(v.is_now(&events[0]));
    assert!(!v.is_now(&events[1]));
    let other_day = view(&events, Date { day: 1, ..DAY });
    assert!(!other_day.is_now(&events[0]));
    let open = Event {
        end: None,
        ..timed(10, "open", Child::A)
    };
    assert!(!v.is_now(&open), "no end: not now");
    let at_end = DayListView { now: t(11, 0), ..v };
    assert!(!at_end.is_now(&events[0]), "end is exclusive");
}

#[test]
fn day_header_font_is_serif_bold_56px() {
    let role = &ROLES[FontId::DayHeader as usize];
    assert_eq!(role.px, 56);
    assert_eq!(role.face, Face::SerifBold);
}

#[test]
fn names_and_times() {
    assert_eq!(weekday_name(DAY), "Wtorek");
    assert_eq!(weekday_name(Date { day: 2, ..DAY }), "Niedziela");
    assert_eq!(hhmm(t(8, 5)), "08:05");
    for name in [
        "Poniedziałek",
        "Wtorek",
        "Środa",
        "Czwartek",
        "Piątek",
        "Sobota",
        "Niedziela",
    ] {
        assert!(
            name.chars().all(|c| text::has_glyph(FontId::DayHeader, c)),
            "{name}"
        );
    }
    assert!("MAT".chars().all(|c| text::has_glyph(FontId::Badge, c)));
    assert!(
        ALL_DAY_LABEL
            .chars()
            .all(|c| text::has_glyph(FontId::TimeStart, c))
    );
}

fn drawn(v: &DayListView<'_>) -> FrameBuffer<alloc::boxed::Box<[u8]>> {
    let mut fb = FrameBuffer::new_boxed();
    v.draw(&mut fb);
    fb
}

fn px(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, x: i32, y: i32) -> Option<Gray4> {
    fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?)
}

/// Darkest non-white level in a band; `None` when the band is empty.
fn darkest_ink(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, r: Rect) -> Option<u8> {
    let mut best = 15u8;
    let mut any = false;
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let Some(c) = px(fb, x, y) else {
                continue;
            };
            if c == Gray4::WHITE {
                continue;
            }
            any = true;
            best = best.min(c.luma());
        }
    }
    any.then_some(best)
}

/// The smallest step of the ladder.
const SMALLEST_STEP: i32 = LADDER[LADDER.len() - 1];

/// The band where the end time draws for one stacked timed row at `row_top`.
fn end_time_band(row_top: i32, row_h: i32) -> Rect {
    let cy = row_top + row_h / 2;
    let top = cy - time_block_h() / 2;
    let end_y0 = top + cap(FontId::TimeStart) + TIME_GAP;
    Rect::new(
        l::TIME_X,
        end_y0,
        l::TIME_START_WIDEST,
        cap(FontId::TimeEnd),
    )
}

#[test]
fn end_time_role_is_bold_and_at_least_44px() {
    let role = &ROLES[FontId::TimeEnd as usize];
    assert!(role.px >= 44, "end time is {} px", role.px);
    assert!(matches!(role.face, Face::SansBold | Face::SansSemiBold));
    assert!(
        INLINE_SEP
            .chars()
            .all(|c| text::has_glyph(FontId::TimeEnd, c))
    );
    assert!(
        "0123456789:"
            .chars()
            .all(|c| text::has_glyph(FontId::TimeEnd, c))
    );
}

/// Top and bottom Y of the ink in the time column of one row; `None` when the column is empty.
///
/// The band skips the 2 px row separator at the bottom of the row.
fn time_ink_span(
    fb: &FrameBuffer<alloc::boxed::Box<[u8]>>,
    row_top: i32,
    row_h: i32,
) -> Option<(i32, i32)> {
    let right = title_x(row_h) - 1;
    let has_ink =
        |y: i32| (l::TIME_X..right).any(|x| px(fb, x, y).is_some_and(|c| c != Gray4::WHITE));
    let mut rows = (row_top..row_top + row_h - 2).filter(|&y| has_ink(y));
    let first = rows.next()?;
    Some((first, rows.next_back().unwrap_or(first)))
}

/// `count` timed events of 90 min, one each hour from 01:00 (after the [`early`] time).
fn hourly_rows(count: usize) -> Vec<Event> {
    (1..=count)
        .map(|i| Event {
            end: Some(t(u8::try_from(i).unwrap() + 1, 30)),
            ..timed(u8::try_from(i).unwrap(), "e", Child::A)
        })
        .collect()
}

/// Timed events that give the ladder step `row_h` in the default list room.
fn events_for_step(row_h: i32) -> Vec<Event> {
    let count = (1..20)
        .find(|&n| fit(0, n, LIST_ROOM).step == row_h)
        .unwrap();
    hourly_rows(count)
}

#[test]
fn end_time_clears_the_next_start_time_at_every_row_height() {
    for count in 2..14 {
        let events = hourly_rows(count);
        let v = early(&events, DAY);
        let fb = drawn(&v);
        let row_h = v.fit().row_h;
        let shown = i32::try_from(v.fit().shown).unwrap();
        for i in 0..shown - 1 {
            let top = l::LIST_TOP + i * row_h;
            let (_, end_bottom) = time_ink_span(&fb, top, row_h).expect("time ink");
            let (next_top, _) = time_ink_span(&fb, top + row_h, row_h).expect("next time ink");
            let clear = next_top - end_bottom - 1;
            assert!(
                clear >= MIN_ROW_CLEAR,
                "{count} rows of {row_h} px, row {i}: {clear} px to the next start time"
            );
        }
    }
}

#[test]
fn stacked_times_only_where_the_row_holds_them() {
    assert!(stacked(132));
    for row_h in LADDER {
        assert_eq!(
            stacked(row_h),
            row_h - time_block_h() - CAP_OVERSHOOT >= MIN_ROW_CLEAR
        );
        let expected = if stacked(row_h) {
            l::TITLE_X
        } else {
            l::TITLE_X_INLINE
        };
        assert_eq!(title_x(row_h), expected);
    }
    assert!(!stacked(SMALLEST_STEP));
}

#[test]
fn inline_title_column_starts_after_the_widest_inline_time() {
    let start = i32::try_from(text::measure(FontId::TimeStart, "00:00")).unwrap();
    let tail = alloc::format!("{INLINE_SEP}00:00");
    let end = i32::try_from(text::measure(FontId::TimeEnd, &tail)).unwrap();
    assert_eq!(
        start + end,
        l::TIME_INLINE_WIDEST,
        "update TIME_INLINE_WIDEST"
    );
    assert_eq!(
        l::TITLE_X_INLINE,
        l::TIME_X + l::TIME_INLINE_WIDEST + l::TIME_TITLE_GAP
    );
}

#[test]
fn inline_row_draws_the_end_time_on_the_start_line() {
    let row_h = SMALLEST_STEP;
    let fb = drawn(&early(&events_for_step(row_h), DAY));
    let start_w = i32::try_from(text::measure(FontId::TimeStart, "00:00")).unwrap();
    let end = Rect::new(
        l::TIME_X + start_w,
        l::LIST_TOP,
        l::TIME_INLINE_WIDEST - start_w,
        row_h - 2,
    );
    assert_eq!(
        darkest_ink(&fb, end),
        Some(END_TIME_INK.luma()),
        "end time after the start time"
    );
}

/// #115 asks for a black end time or an agreed dark level; #219 U4 agrees on grey 51.
#[test]
fn future_end_time_ink_is_dark_grey_51_not_light_grey() {
    assert_eq!(END_TIME_INK.luma(), 3, "grey 51");
    let fb = drawn(&early(&[timed(8, "e", Child::A)], DAY));
    let band = end_time_band(l::LIST_TOP, ROW_H);
    assert_eq!(
        darkest_ink(&fb, band),
        Some(END_TIME_INK.luma()),
        "end time ink must be grey 51"
    );
}

#[test]
fn now_row_has_a_light_background_and_no_separator() {
    let events = vec![timed(10, "now", Child::A), timed(12, "later", Child::M)];
    let fb = drawn(&view(&events, DAY));
    assert_eq!(px(&fb, 1830, l::LIST_TOP + 5), Some(LIGHT));
    assert_eq!(px(&fb, 1830, l::LIST_TOP + ROW_H - 1), Some(Gray4::WHITE));
    assert_eq!(px(&fb, 1830, l::LIST_TOP + 2 * ROW_H - 1), Some(SEPARATOR));
    assert_eq!(px(&fb, 1830, l::LIST_TOP + ROW_H + 5), Some(Gray4::WHITE));
}

#[test]
fn badges_follow_spec_5() {
    let events = vec![
        timed(8, "m", Child::M),
        timed(9, "a", Child::A),
        timed(12, "t", Child::T),
    ];
    let fb = drawn(&view(&events, DAY));
    let corner = |row: i32| {
        let y = l::LIST_TOP + row * ROW_H + (ROW_H - l::BADGE) / 2;
        (
            px(&fb, l::RIGHT_X + l::MARGIN + 1, y + 1),
            px(&fb, l::RIGHT_X + l::MARGIN + 6, y + 6),
        )
    };
    assert_eq!(
        corner(0),
        (Some(Gray4::BLACK), Some(Gray4::BLACK)),
        "M is filled black"
    );
    assert_eq!(
        corner(1),
        (Some(Gray4::BLACK), Some(Gray4::WHITE)),
        "A: frame and white inside"
    );
    assert_eq!(
        corner(2),
        (Some(Gray4::BLACK), Some(LIGHT)),
        "T: frame and grey inside"
    );
}

#[test]
fn other_day_list_starts_at_list_top_with_no_date_header() {
    let events = vec![timed(8, "m", Child::M)];
    let v = view(&events, Date { day: 1, ..DAY });
    assert_eq!(v.top(), l::LIST_TOP);
    let fb = drawn(&v);
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP + ROW_H - 1),
        Some(SEPARATOR),
        "first row starts at LIST_TOP"
    );
}

fn separator_rows(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, top: i32, h: i32, n: i32) -> bool {
    (1..=n).all(|k| px(fb, 1830, top + k * h - 1) == Some(SEPARATOR))
}

fn ink_in(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, r: Rect) -> usize {
    (r.y..r.y + r.h)
        .flat_map(|y| (r.x..r.x + r.w).map(move |x| (x, y)))
        .filter(|&(x, y)| px(fb, x, y) == Some(Gray4::BLACK))
        .count()
}

/// The places of the old pager: the dots and the ">" button.
fn old_pager_ink(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>) -> usize {
    let dots = Rect::new(1276 - 60, 832, 120, 16);
    let next = Rect::new(1836 - 24 - 88 + 20, 796 + 20, 48, 48);
    ink_in(fb, dots) + ink_in(fb, next)
}

/// A view of today before all events: no "now" row and no row that ended.
fn early(events: &[Event], today: Date) -> DayListView<'_> {
    DayListView::new(DAY, today, t(0, 0), events)
}

#[test]
fn dense_day_fits_on_one_page_without_a_pager() {
    let nine: Vec<Event> = (8..17).map(|h| timed(h, "e", Child::A)).collect();
    let mut v = early(&nine, DAY);
    v = v.list_bottom(l::LIST_TOP + l::LIST_DENSE_H);
    let fb = drawn(&v);
    let row_h = v.fit().row_h;
    assert!(
        separator_rows(&fb, l::LIST_TOP, row_h, 9),
        "nine rows of {row_h} px"
    );
    assert_eq!(old_pager_ink(&fb), 0);
    let six: Vec<Event> = (8..14).map(|h| timed(h, "e", Child::A)).collect();
    let v = early(&six, DAY);
    let row_h = v.fit().row_h;
    let fb = drawn(&v);
    assert!(
        separator_rows(&fb, l::LIST_TOP, row_h, 6),
        "six rows of {row_h} px"
    );
}

#[test]
fn ten_events_in_dense_list_room_have_no_more_row() {
    let timed: Vec<Event> = (8..17).map(|h| timed(h, "e", Child::A)).collect();
    let mut events = vec![all_day("off")];
    events.extend(timed);
    let room = l::LIST_DENSE_H;
    let f = fit(1, 9, room);
    assert_eq!(f.more, 0, "one all-day and nine timed in the 3/4 room");
    assert_eq!(f.shown, 9);
}

#[test]
fn rows_that_do_not_fit_end_with_a_more_row() {
    let many: Vec<Event> = (6..18).map(|h| timed(h, "e", Child::A)).collect();
    let v = early(&many, DAY);
    let fit = v.fit();
    let fb = drawn(&v);
    let shown = i32::try_from(fit.shown).unwrap_or(i32::MAX);
    assert!(
        separator_rows(&fb, l::LIST_TOP, fit.row_h, shown),
        "shown event rows"
    );
    let more = Rect::new(
        l::RIGHT_X,
        l::LIST_TOP + shown * fit.row_h,
        l::RIGHT_W,
        fit.row_h,
    );
    assert!(ink_in(&fb, more) > 0, "the +4 row");
    assert_eq!(old_pager_ink(&fb), 0);
    assert!(
        "+0123456789"
            .chars()
            .all(|c| text::has_glyph(FontId::EventTitle, c))
    );
}

#[test]
fn all_day_row_takes_the_ladder_height() {
    let mut events: Vec<Event> = (8..16).map(|h| timed(h, "e", Child::A)).collect();
    events.push(all_day("x"));
    let v = early(&events, DAY);
    let fit = v.fit();
    let fb = drawn(&v);
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP + fit.row_h - 1),
        Some(ALL_DAY_RULE),
        "rule under the all-day row"
    );
    assert!(separator_rows(&fb, l::LIST_TOP + fit.row_h, fit.row_h, 8));
}

#[test]
fn all_day_label_fits_before_title_x() {
    let room = u32::try_from(l::TITLE_X - l::TIME_X - l::TIME_TITLE_GAP).unwrap();
    for line in ALL_DAY_LABEL_LINES {
        let w = text::measure(FontId::TimeStart, line);
        assert!(w <= room, "label line {line:?} width {w} exceeds {room}");
    }
}

#[test]
fn all_day_row_uses_event_title_and_black_caption_ink() {
    let events = vec![all_day("Wycieczka"), timed(9, "lekcja", Child::A)];
    let v = early(&events, DAY);
    let fit = v.fit();
    let fb = drawn(&v);
    let row_h = fit.row_h;
    let title_band = Rect::new(
        l::TITLE_X,
        l::LIST_TOP,
        l::TITLE_RIGHT - l::TITLE_X,
        row_h - 2,
    );
    assert_eq!(
        darkest_ink(&fb, title_band),
        Some(0),
        "title uses black EventTitle ink"
    );
    let label_col = Rect::new(
        l::TIME_X,
        l::LIST_TOP,
        l::TITLE_X - l::TIME_X - 1,
        row_h - 2,
    );
    assert_eq!(
        darkest_ink(&fb, label_col),
        Some(0),
        "all-day label in the time column"
    );
    let baseline = text::centre_baseline(FontId::EventTitle, l::LIST_TOP + row_h / 2);
    let font_px = i32::from(text::px(FontId::EventTitle));
    let title_x = first_title_ink_x(&fb, l::TITLE_X, baseline, font_px).expect("title ink");
    assert!(
        (l::TITLE_X..l::TITLE_X + 3).contains(&title_x),
        "title ink at {title_x}, expected near TITLE_X {}",
        l::TITLE_X
    );
}

#[test]
fn two_all_day_events_use_two_ladder_rows() {
    let events = vec![
        all_day("Pierwsze"),
        all_day("Drugie"),
        timed(9, "lekcja", Child::A),
    ];
    let v = early(&events, DAY);
    let fit = v.fit();
    assert_eq!(fit.all_day_h, fit.row_h * 2);
    let fb = drawn(&v);
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP + fit.row_h - 1),
        Some(SEPARATOR),
        "first all-day row"
    );
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP + 2 * fit.row_h - 1),
        Some(ALL_DAY_RULE),
        "rule under the second all-day row"
    );
}

/// The rows of `fb` (x = 1830) from `top` down to `bottom` that have `colour`.
fn rows_with(
    fb: &FrameBuffer<alloc::boxed::Box<[u8]>>,
    top: i32,
    bottom: i32,
    colour: Gray4,
) -> Vec<i32> {
    (top..bottom)
        .filter(|&y| px(fb, 1830, y) == Some(colour))
        .collect()
}

/// Checks the all-day rule: one black line of `ALL_DAY_RULE_H` px at the bottom of the last
/// all-day row, across the list width, and no other black line in the list column.
fn check_all_day_rule(all_day_count: usize, bottom: i32) {
    let mut events: Vec<Event> = (0..all_day_count).map(|_| all_day("Wolne")).collect();
    events.extend((8..12).map(|h| timed(h, "lekcja", Child::A)));
    let v = early(&events, DAY).list_bottom(bottom);
    let fit = v.fit();
    let fb = drawn(&v);
    let rule_y = l::LIST_TOP + fit.all_day_h - ALL_DAY_RULE_H;
    let expected: Vec<i32> = (rule_y..rule_y + ALL_DAY_RULE_H).collect();
    let label = alloc::format!("{all_day_count} all-day, bottom {bottom}");
    assert_eq!(
        rows_with(&fb, l::LIST_TOP, bottom, ALL_DAY_RULE),
        expected,
        "{label}"
    );
    for x in [l::RIGHT_X, l::RIGHT_X + l::RIGHT_W - 1] {
        assert_eq!(px(&fb, x, rule_y), Some(ALL_DAY_RULE), "{label}: x {x}");
    }
    assert_eq!(
        px(&fb, l::RIGHT_X + l::RIGHT_W, rule_y),
        Some(Gray4::WHITE),
        "{label}: rule stays in the list"
    );
    assert!(
        separator_rows(&fb, l::LIST_TOP + fit.all_day_h, fit.row_h, 4),
        "{label}: timed rows keep the grey separator"
    );
}

#[test]
fn rule_under_the_last_all_day_row_separates_the_timed_rows() {
    for bottom in [
        l::LIST_TOP + l::LIST_NORMAL_H,
        l::LIST_TOP + l::LIST_DENSE_H,
    ] {
        for all_day_count in [1, 2] {
            check_all_day_rule(all_day_count, bottom);
        }
    }
}

#[test]
fn rule_is_black_where_a_row_separator_is_grey() {
    assert_eq!(ALL_DAY_RULE, Gray4::BLACK);
    assert!(ALL_DAY_RULE.luma() < SEPARATOR.luma());
}

#[test]
fn two_line_all_day_title_does_not_touch_the_rule() {
    let mut events = vec![all_day(LONG_TITLE)];
    events.extend((8..15).map(|h| timed(h, "lekcja", Child::A)));
    let v = early(&events, DAY).list_bottom(l::LIST_TOP + l::LIST_DENSE_H);
    let row_h = v.fit().row_h;
    let fb = drawn(&v);
    assert!(second_line_ink(&fb, row_h, 0) > 0, "title on 2 lines");
    let rule_y = l::LIST_TOP + row_h - ALL_DAY_RULE_H;
    assert_eq!(px(&fb, 1830, rule_y), Some(ALL_DAY_RULE));
    let above = Rect::new(l::RIGHT_X, rule_y - 1, l::RIGHT_W, 1);
    assert_eq!(ink_in(&fb, above), 0, "1 px clear above the rule");
}

#[test]
fn no_rule_without_all_day_events_or_without_timed_events() {
    let timed_only: Vec<Event> = (8..12).map(|h| timed(h, "lekcja", Child::A)).collect();
    let v = early(&timed_only, DAY);
    let fb = drawn(&v);
    let row_h = v.fit().row_h;
    assert!(separator_rows(&fb, l::LIST_TOP, row_h, 4));
    assert!(
        rows_with(&fb, 0, l::LIST_TOP + 4 * row_h, ALL_DAY_RULE).is_empty(),
        "no black line"
    );
    let only_all_day = vec![all_day("Wolne")];
    let v = early(&only_all_day, DAY);
    let fb = drawn(&v);
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP + v.fit().row_h - 1),
        Some(SEPARATOR),
        "no timed row below: the usual separator"
    );
}

#[test]
fn all_day_row_draws_shared_person_markers() {
    let mut event = all_day("Wspólne");
    event.child = Child::M;
    event.with = vec![Child::A];
    let events = vec![event];
    let v = early(&events, DAY);
    let row_h = v.fit().row_h;
    let fb = drawn(&v);
    let badge_y = l::LIST_TOP + (row_h - l::BADGE) / 2;
    let first_x = l::RIGHT_X + l::MARGIN;
    let second_x = first_x + l::BADGE_STEP;
    assert_eq!(
        (
            px(&fb, first_x + 1, badge_y + 1),
            px(&fb, first_x + 6, badge_y + 6)
        ),
        (Some(Gray4::BLACK), Some(Gray4::BLACK)),
        "first marker is M"
    );
    assert_eq!(
        (
            px(&fb, second_x + 1, badge_y + 1),
            px(&fb, second_x + 6, badge_y + 6)
        ),
        (Some(Gray4::BLACK), Some(Gray4::WHITE)),
        "second marker is A"
    );
}

#[test]
fn day_list_and_home_draw_no_second_today_button() {
    let sources = [
        include_str!("mod.rs"),
        include_str!("ladder.rs"),
        include_str!("../home/mod.rs"),
        include_str!("../home/nav/mod.rs"),
    ];
    for source in sources {
        assert!(!source.contains("Dziś"), "only the month grid draws it");
    }
}

/// First non-white x in a vertical band around the title baseline, at or after `from_x`.
///
/// The band is from three quarters of the font size above the baseline to one quarter
/// below it, so it covers the title glyphs and ignores the end-time line.
fn first_title_ink_x(
    fb: &FrameBuffer<alloc::boxed::Box<[u8]>>,
    from_x: i32,
    baseline: i32,
    font_px: i32,
) -> Option<i32> {
    let top = baseline - font_px * 3 / 4;
    let bottom = baseline + font_px / 4;
    (from_x..l::TITLE_RIGHT)
        .find(|&x| (top..bottom).any(|y| px(fb, x, y).is_some_and(|c| c != Gray4::WHITE)))
}

/// Timed event with an exact start minute (for title-column gap checks).
fn timed_at(start: Time, title: &str) -> Event {
    Event {
        date: DAY,
        start: Some(start),
        end: Some(t(start.hour.saturating_add(1), start.minute)),
        all_day: false,
        title: String::from(title),
        child: Child::A,
        with: Vec::new(),
        location: None,
        exam: false,
    }
}

#[test]
fn shared_row_draws_two_markers_and_title_after_the_second() {
    let mut event = timed(15, "Wspólne", Child::M);
    event.with = vec![Child::A];
    let fb = drawn(&early(&[event], DAY));
    let row_h = ROW_H;
    let badge_y = l::LIST_TOP + (row_h - l::BADGE) / 2;
    let first_x = l::RIGHT_X + l::MARGIN;
    let second_x = first_x + l::BADGE_STEP;
    assert_eq!(
        (
            px(&fb, first_x + 1, badge_y + 1),
            px(&fb, first_x + 6, badge_y + 6)
        ),
        (Some(Gray4::BLACK), Some(Gray4::BLACK)),
        "first marker is M"
    );
    assert_eq!(
        (
            px(&fb, second_x + 1, badge_y + 1),
            px(&fb, second_x + 6, badge_y + 6)
        ),
        (Some(Gray4::BLACK), Some(Gray4::WHITE)),
        "second marker is A"
    );
    let baseline = text::centre_baseline(FontId::EventTitle, l::LIST_TOP + row_h / 2);
    let font_px = i32::from(text::px(FontId::EventTitle));
    let expected_title_x = l::TITLE_X + l::BADGE_STEP;
    assert!(
        expected_title_x >= second_x + l::BADGE,
        "title column {expected_title_x} must start after the second marker (ends at {})",
        second_x + l::BADGE
    );
    // Search after the shifted time column so start-time ink is not mistaken for the title.
    let after_time = l::TIME_X + l::BADGE_STEP + l::TIME_START_WIDEST;
    let title_x = first_title_ink_x(&fb, after_time, baseline, font_px).expect("title");
    assert!(
        (expected_title_x..expected_title_x + 3).contains(&title_x),
        "title ink at {title_x}, expected near {expected_title_x} (one extra marker)"
    );
}

#[test]
fn title_column_is_fixed_with_gap_after_widest_time() {
    let widest = i32::try_from(text::measure(FontId::TimeStart, "00:00")).unwrap();
    assert_eq!(
        widest,
        l::TIME_START_WIDEST,
        "update TIME_START_WIDEST when the TimeStart font changes"
    );
    assert_eq!(
        l::TITLE_X,
        l::TIME_X + l::TIME_START_WIDEST + l::TIME_TITLE_GAP
    );
    const { assert!(l::TIME_TITLE_GAP >= 16) };

    let starts = [t(8, 0), t(8, 55), t(10, 45), t(11, 55), t(23, 59)];
    let events: Vec<Event> = starts
        .iter()
        .map(|start| timed_at(*start, "1. Title"))
        .collect();
    let v = early(&events, DAY);
    let fb = drawn(&v);
    let row_h = v.fit().row_h;
    let font_px = i32::from(text::px(FontId::EventTitle));
    let mut title_xs = Vec::new();
    for (i, start) in starts.iter().enumerate() {
        let time_w = i32::try_from(text::measure(FontId::TimeStart, &hhmm(*start))).unwrap();
        let gap = l::TITLE_X - l::TIME_X - time_w;
        assert!(
            gap >= l::TIME_TITLE_GAP,
            "{}: gap after start time is {gap}, need >= {}",
            hhmm(*start),
            l::TIME_TITLE_GAP
        );
        let y = l::LIST_TOP + i32::try_from(i).unwrap() * row_h;
        let baseline = text::centre_baseline(FontId::EventTitle, y + row_h / 2);
        let title_x =
            first_title_ink_x(&fb, l::TIME_X + time_w, baseline, font_px).expect("title ink");
        title_xs.push(title_x);
    }
    assert_eq!(title_xs.len(), starts.len());
    assert!(
        title_xs.windows(2).all(|w| w[0] == w[1]),
        "title x must be the same for all rows: {title_xs:?}"
    );
    // Glyph left bearing can put the first ink one or two px after TITLE_X.
    let first = title_xs[0];
    assert!(
        (l::TITLE_X..l::TITLE_X + 3).contains(&first),
        "title ink at {first}, expected near TITLE_X {}",
        l::TITLE_X
    );
}

/// An invented title that does not fit on one line of the title column.
const LONG_TITLE: &str = "Bardzo długie zajęcia dodatkowe w szkole muzycznej po lekcjach";

#[test]
fn long_title_wraps_to_two_lines_when_the_row_holds_them() {
    let room = u32::try_from(l::TITLE_RIGHT - l::TITLE_X).unwrap();
    assert!(text::measure(FontId::EventTitle, LONG_TITLE) > room);
    let lines = title_lines(LONG_TITLE, room, 120);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        !lines[0].ends_with('…'),
        "ellipsis only on line 2: {lines:?}"
    );
    assert!(
        lines
            .iter()
            .all(|s| text::measure(FontId::EventTitle, s) <= room)
    );
    assert_eq!(title_lines(LONG_TITLE, room, 132).len(), 2);
    let one = title_lines(LONG_TITLE, room, 107);
    assert_eq!(one.len(), 1, "a 107 px row holds one line");
    assert!(one[0].ends_with('…'));
    assert_eq!(title_lines("Basen", room, 132), vec![String::from("Basen")]);
}

/// Black ink in the band where line 2 of a title draws, in the timed row `i`.
fn second_line_ink(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, row_h: i32, i: i32) -> usize {
    let cy = l::LIST_TOP + i * row_h + row_h / 2;
    ink_in(
        fb,
        Rect::new(l::TITLE_X, cy + 30, l::TITLE_RIGHT - l::TITLE_X, 14),
    )
}

#[test]
fn dense_day_rows_fill_the_list_and_long_titles_use_two_lines() {
    let mut events = vec![all_day("Dzień sportu")];
    events.extend((8..15).map(|h| timed(h, LONG_TITLE, Child::A)));
    events.push(Event {
        date: Date { day: 5, ..DAY },
        ..timed(16, "Basen", Child::M)
    });
    events[7].title = String::from("Basen");
    let v = early(&events, DAY).list_bottom(l::LIST_TOP + l::LIST_DENSE_H);
    let fb = drawn(&v);
    let row_h = v.fit().row_h;
    assert!(row_h >= 116, "row {row_h}");
    assert_eq!(px(&fb, 1830, l::LIST_TOP + row_h - 1), Some(ALL_DAY_RULE));
    assert!(separator_rows(&fb, l::LIST_TOP + row_h, row_h, 7));
    let unused = l::LIST_DENSE_H - 8 * row_h;
    assert!((0..=7).contains(&unused), "{unused} px under the last row");
    assert!(second_line_ink(&fb, row_h, 1) > 0, "long title on 2 lines");
    assert_eq!(second_line_ink(&fb, row_h, 7), 0, "short title on 1 line");
}

/// Baseline of a one-line title in a row of `row_h` px at `row_top`.
fn title_base(row_top: i32, row_h: i32) -> i32 {
    text::centre_baseline(FontId::EventTitle, row_top + row_h / 2)
}

/// The title column band of a one-line title with its baseline at `base`.
fn title_band(base: i32) -> Rect {
    Rect::new(l::TITLE_X, base - 44, l::TITLE_RIGHT - l::TITLE_X, 58)
}

/// Last x with non-white ink in `r`.
fn last_ink_x(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, r: Rect) -> Option<i32> {
    (r.x..r.x + r.w)
        .rev()
        .find(|&x| (r.y..r.y + r.h).any(|y| px(fb, x, y).is_some_and(|c| c != Gray4::WHITE)))
}

fn title_w(title: &str) -> i32 {
    width(text::measure(FontId::EventTitle, title))
}

/// True when the strikethrough of a one-line `title` at `base` is drawn in `colour`.
fn struck(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, base: i32, title: &str) -> bool {
    let y = strike_y(base);
    (l::TITLE_X..l::TITLE_X + title_w(title)).all(|x| px(fb, x, y) == Some(CANCELLED_INK))
}

/// A pixel on the ring of the cancelled mark of a row with `markers` badges.
fn mark_ring_px(
    fb: &FrameBuffer<alloc::boxed::Box<[u8]>>,
    markers: usize,
    cy: i32,
) -> Option<Gray4> {
    let c = cancel_mark_centre(markers, cy);
    px(fb, c.x + i32::from(CANCEL_D) / 2 - 2, c.y)
}

#[test]
fn cancelled_row_draws_the_clean_title_grey_struck_with_the_mark() {
    let events = vec![timed(10, "Basen [ODWOŁANA]", Child::A)];
    let fb = drawn(&view(&events, DAY));
    let base = title_base(l::LIST_TOP, ROW_H);
    assert!(struck(&fb, base, "Basen"));
    assert_eq!(
        darkest_ink(&fb, title_band(base)),
        Some(CANCELLED_INK.luma())
    );
    let end = last_ink_x(&fb, title_band(base)).unwrap();
    assert!(
        end < l::TITLE_X + title_w("Basen") + 2,
        "no token glyphs: {end}"
    );
    let times = Rect::new(l::TIME_X, l::LIST_TOP, l::TITLE_X - l::TIME_X, ROW_H - 2);
    assert_eq!(
        darkest_ink(&fb, times),
        Some(CANCELLED_INK.luma()),
        "grey times"
    );
    let cy = l::LIST_TOP + ROW_H / 2;
    assert_eq!(mark_ring_px(&fb, 1, cy), Some(Gray4::BLACK));
    let plain = vec![timed(10, "Basen", Child::A)];
    assert_eq!(
        mark_ring_px(&drawn(&early(&plain, DAY)), 1, cy),
        Some(Gray4::WHITE)
    );
}

#[test]
fn cancelled_event_is_not_the_now_row() {
    let events = vec![timed(10, "Basen [odwołane]", Child::A)];
    let fb = drawn(&view(&events, DAY));
    assert_eq!(px(&fb, 1830, l::LIST_TOP + 5), Some(Gray4::WHITE));
    assert_eq!(px(&fb, 1830, l::LIST_TOP + ROW_H - 1), Some(SEPARATOR));
}

#[test]
fn cancelled_title_uses_the_full_title_width() {
    let clean = "Zajęcia dodatkowe z plastyki";
    let raw = alloc::format!("{clean} [ODWOŁANA]");
    let room = u32::try_from(l::TITLE_RIGHT - l::TITLE_X).unwrap();
    assert!(text::measure(FontId::EventTitle, clean) <= room);
    assert!(text::measure(FontId::EventTitle, &raw) > room);
    let frame = |title: &str| {
        let events = vec![timed(10, title, Child::M)];
        drawn(&early(&events, DAY))
    };
    let fb = frame(&raw);
    assert!(struck(&fb, title_base(l::LIST_TOP, ROW_H), clean));
    for same in [
        "[odwołana] Zajęcia dodatkowe z plastyki",
        "Zajęcia  dodatkowe [Odwołana] z plastyki",
    ] {
        assert_eq!(frame(same).bytes(), fb.bytes(), "{same}");
    }
}

#[test]
fn other_token_draws_a_grey_tag_only_when_room_is_left() {
    let frame = |title: &str| {
        let events = vec![timed(10, title, Child::M)];
        drawn(&early(&events, DAY))
    };
    let base = title_base(l::LIST_TOP, ROW_H);
    let fb = frame("Basen [usunięte?]");
    let x = l::TITLE_X + title_w("Basen") + 2;
    let tag = Rect::new(x, base - 44, l::TITLE_RIGHT - x, 58);
    assert_eq!(
        darkest_ink(&fb, tag),
        Some(TAG_INK.luma()),
        "grey tag after the title"
    );
    let fit = frame("Basen");
    assert_eq!(darkest_ink(&fit, tag), None);
    let long = alloc::format!("{LONG_TITLE} [usunięte?]");
    assert_eq!(
        frame(&long).bytes(),
        frame(LONG_TITLE).bytes(),
        "no tag, no cut"
    );
}

#[test]
fn cancelled_all_day_row_uses_the_cancelled_style() {
    let events = vec![
        all_day("Dzień sportu [ODWOŁANY]"),
        timed(12, "Basen", Child::M),
    ];
    let v = early(&events, DAY);
    let fb = drawn(&v);
    let row_h = v.fit().row_h;
    let base = title_base(l::LIST_TOP, row_h);
    assert!(struck(&fb, base, "Dzień sportu"));
    assert_eq!(
        darkest_ink(&fb, title_band(base)),
        Some(CANCELLED_INK.luma())
    );
    let cy = l::LIST_TOP + row_h / 2;
    assert_eq!(mark_ring_px(&fb, 1, cy), Some(Gray4::BLACK));
    let next = title_base(l::LIST_TOP + row_h, row_h);
    assert_eq!(
        darkest_ink(&fb, title_band(next)),
        Some(0),
        "timed row stays black"
    );
}

/// Two invented all-day titles (#204): each one fits on one line of the title column, but the
/// two together with ` · ` do not.
const LONG_ALL_DAY: [&str; 2] = ["Wycieczka do muzeum", "Dzień otwarty w szkole"];

/// The [`LONG_ALL_DAY`] events, then seven timed events.
fn two_long_all_day_day() -> Vec<Event> {
    let mut events: Vec<Event> = LONG_ALL_DAY.iter().map(|t| all_day(t)).collect();
    events.extend((8..15).map(|h| timed(h, "lekcja", Child::A)));
    events
}

#[test]
fn two_long_all_day_titles_use_two_rows_with_no_ellipsis() {
    let events = two_long_all_day_day();
    let joined = alloc::format!("{} · {}", LONG_ALL_DAY[0], LONG_ALL_DAY[1]);
    for bottom in [l::LIST_BOTTOM, l::LIST_TOP + l::LIST_DENSE_H] {
        let v = early(&events, DAY).list_bottom(bottom);
        let fit = v.fit();
        let left = title_x(fit.row_h);
        let room = u32::try_from(l::TITLE_RIGHT - left).unwrap();
        assert!(
            text::measure(FontId::EventTitle, &joined) > room,
            "one line is too short"
        );
        assert_eq!(fit.all_day_h, 2 * fit.row_h, "bottom {bottom}");
        assert_eq!((fit.shown, fit.more), (7, 0), "no timed event hides");
        let fb = drawn(&v);
        for (i, title) in (0i32..).zip(LONG_ALL_DAY) {
            assert_eq!(
                title_lines(title, room, fit.row_h),
                vec![String::from(title)]
            );
            let base = title_base(l::LIST_TOP + i * fit.row_h, fit.row_h);
            let band = Rect::new(left, base - 44, l::TITLE_RIGHT - left, 58);
            let end = last_ink_x(&fb, band).expect("title ink");
            let full = left + title_w(title);
            assert!(
                (full - 6..full + 2).contains(&end),
                "bottom {bottom}, row {i}: ink ends at {end}, full title at {full}"
            );
        }
    }
}

#[test]
fn ladder_room_includes_every_all_day_row() {
    assert_eq!(fit(2, 7, LIST_ROOM), fit_of(84, 94, 188, 7, 0, 2));
    assert_eq!(fit(2, 7, l::LIST_DENSE_H), fit_of(96, 106, 212, 7, 0, 0));
    assert_eq!(fit(1, 7, LIST_ROOM).all_day_rows(), 1);
    assert_eq!(fit(2, 7, LIST_ROOM).all_day_rows(), 2);
    assert_eq!(fit(0, 7, LIST_ROOM).all_day_rows(), 0);
    assert_eq!(fit(2, 12, LIST_ROOM).all_day_rows(), 2, "+N step");
}

#[test]
fn short_all_day_titles_keep_one_row_each() {
    let one = vec![all_day("Wolne"), timed(9, "lekcja", Child::A)];
    let fit = early(&one, DAY).fit();
    assert_eq!((fit.all_day_rows(), fit.all_day_h), (1, fit.row_h));
    let two = vec![
        all_day("Wolne"),
        all_day("Basen"),
        timed(9, "lekcja", Child::A),
    ];
    assert_eq!(early(&two, DAY).fit().all_day_rows(), 2);
}

#[test]
fn all_day_log_line_gives_events_and_rows() {
    let events = two_long_all_day_day();
    for (from, want) in [
        (0, "all-day: 2 events, 2 rows"),
        (1, "all-day: 1 events, 1 rows"),
        (2, "all-day: 0 events, 0 rows"),
    ] {
        let v = early(&events[from..], DAY);
        let (all_day, _) = v.rows();
        assert_eq!(v.fit().all_day_log_line(all_day.len()), want);
    }
}

/// Bands of a one-line timed row at `row_top`: the start time, the end time and the title.
fn row_bands(row_top: i32) -> (Rect, Rect, Rect) {
    let cy = row_top + ROW_H / 2;
    let top = cy - time_block_h() / 2;
    let start = Rect::new(l::TIME_X, top, l::TIME_START_WIDEST, cap(FontId::TimeStart));
    (
        start,
        end_time_band(row_top, ROW_H),
        title_band(title_base(row_top, ROW_H)),
    )
}

#[test]
fn ended_event_today_is_grey_85_and_a_future_one_black() {
    let events = vec![timed(8, "Basen", Child::A), timed(12, "Obiad", Child::M)];
    let fb = drawn(&view(&events, DAY));
    let (start, end, title) = row_bands(l::LIST_TOP);
    for band in [start, end, title] {
        assert_eq!(
            darkest_ink(&fb, band),
            Some(ENDED_INK.luma()),
            "ended row is grey 85"
        );
    }
    let (start, end, title) = row_bands(l::LIST_TOP + ROW_H);
    assert_eq!(darkest_ink(&fb, start), Some(0), "future start is black");
    assert_eq!(darkest_ink(&fb, title), Some(0), "future title is black");
    assert_eq!(
        darkest_ink(&fb, end),
        Some(END_TIME_INK.luma()),
        "future end time is grey 51"
    );
}

#[test]
fn ended_needs_today_an_end_and_an_end_not_after_now() {
    let events = vec![timed(8, "a", Child::A), timed(10, "b", Child::A)];
    let v = view(&events, DAY);
    assert!(v.is_ended(&events[0]));
    assert!(!v.is_ended(&events[1]), "now row did not end");
    let next_day = DayListView {
        today: Date { day: 5, ..DAY },
        ..v
    };
    assert!(!next_day.is_ended(&events[0]), "only today");
    let open = Event {
        end: None,
        ..timed(8, "open", Child::A)
    };
    assert!(!v.is_ended(&open), "no end: not ended");
    let at_end = DayListView { now: t(9, 0), ..v };
    assert!(at_end.is_ended(&events[0]), "ended at its end time");
    let overnight = Event {
        end: Some(t(1, 0)),
        ..timed(22, "night", Child::A)
    };
    assert!(!v.is_ended(&overnight), "ends after midnight");
}

#[test]
fn now_row_and_other_days_keep_black_text_with_a_grey_51_end_time() {
    let events = vec![timed(10, "Basen", Child::A)];
    for today in [DAY, Date { day: 5, ..DAY }] {
        let fb = drawn(&view(&events, today));
        let (start, end, title) = row_bands(l::LIST_TOP);
        assert_eq!(darkest_ink(&fb, start), Some(0));
        assert_eq!(darkest_ink(&fb, title), Some(0));
        assert_eq!(darkest_ink(&fb, end), Some(END_TIME_INK.luma()));
    }
}

#[test]
fn ended_cancelled_row_keeps_the_cancelled_ink() {
    let events = vec![timed(8, "Basen [ODWOŁANA]", Child::A)];
    let fb = drawn(&view(&events, DAY));
    let (start, end, _) = row_bands(l::LIST_TOP);
    assert_eq!(darkest_ink(&fb, start), Some(CANCELLED_INK.luma()));
    assert_eq!(darkest_ink(&fb, end), Some(CANCELLED_INK.luma()));
}

#[test]
fn empty_day_draws_a_large_sun_in_the_list_centre_and_no_text() {
    assert_eq!(EMPTY_SUN, 160, "sun is about 160 px");
    let fb = drawn(&view(&[], DAY));
    let mut want = FrameBuffer::new_boxed();
    let half = i32::from(EMPTY_SUN) / 2;
    let at = Point::new(
        l::RIGHT_X + l::RIGHT_W / 2 - half,
        i32::midpoint(l::LIST_TOP, l::LIST_BOTTOM) - half,
    );
    let sun = icons::Icon::Weather {
        kind: icons::WeatherKind::Clear,
    };
    icons::draw(&mut want, sun, at, EMPTY_SUN, icons::Style::NORMAL).unwrap();
    assert!(fb.bytes() == want.bytes(), "only the sun is drawn");
}

/// An invented exam event (#221).
fn exam(event: Event) -> Event {
    Event {
        exam: true,
        ..event
    }
}

/// Top-left of the exam badge in a row centred on `cy` with no extra person marker.
fn exam_badge_at(row_h: i32, cy: i32) -> Point {
    Point::new(title_x(row_h), cy - l::BADGE / 2)
}

/// White pixels inside the badge square at `at` (the `!`).
fn white_in_badge(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, at: Point) -> usize {
    let r = Rect::new(at.x + 2, at.y + 2, l::BADGE - 4, l::BADGE - 4);
    (r.y..r.y + r.h)
        .flat_map(|y| (r.x..r.x + r.w).map(move |x| (x, y)))
        .filter(|&(x, y)| px(fb, x, y) == Some(Gray4::WHITE))
        .count()
}

#[test]
fn badge_font_draws_the_exam_bang() {
    assert!(text::has_glyph(FontId::Badge, EXAM_MARK));
    assert_eq!(ROLES[FontId::Badge as usize].face, Face::SansBold);
}

#[test]
fn exam_row_draws_a_black_badge_with_a_white_bang_before_the_title() {
    let events = vec![exam(timed(10, "Sprawdzian", Child::A))];
    let fb = drawn(&early(&events, DAY));
    let cy = l::LIST_TOP + ROW_H / 2;
    let at = exam_badge_at(ROW_H, cy);
    for (dx, dy) in [
        (1, 1),
        (l::BADGE - 2, 1),
        (1, l::BADGE - 2),
        (l::BADGE - 2, l::BADGE - 2),
    ] {
        assert_eq!(
            px(&fb, at.x + dx, at.y + dy),
            Some(Gray4::BLACK),
            "corner {dx},{dy}"
        );
    }
    assert!(white_in_badge(&fb, at) > 40, "white bang in the badge");
    let person = l::RIGHT_X + l::MARGIN;
    assert_eq!(
        px(&fb, person + 6, at.y + 6),
        Some(Gray4::WHITE),
        "person badge A keeps its place and centre line"
    );
    let baseline = text::centre_baseline(FontId::EventTitle, cy);
    let font_px = i32::from(text::px(FontId::EventTitle));
    let title = first_title_ink_x(&fb, at.x + l::BADGE + 1, baseline, font_px).unwrap();
    let expected = l::TITLE_X + l::BADGE_STEP;
    assert!(
        (expected..expected + 3).contains(&title),
        "title ink at {title}, expected near {expected}"
    );
}

#[test]
fn row_without_exam_draws_no_badge_and_keeps_the_title_column() {
    let events = vec![timed(10, "Sprawdzian", Child::A)];
    let fb = drawn(&early(&events, DAY));
    let cy = l::LIST_TOP + ROW_H / 2;
    let at = exam_badge_at(ROW_H, cy);
    assert_eq!(px(&fb, at.x + l::BADGE - 2, at.y + 1), Some(Gray4::WHITE));
    let baseline = text::centre_baseline(FontId::EventTitle, cy);
    let font_px = i32::from(text::px(FontId::EventTitle));
    let title = first_title_ink_x(&fb, l::TITLE_X - 1, baseline, font_px).unwrap();
    assert!((l::TITLE_X..l::TITLE_X + 3).contains(&title), "{title}");
}

#[test]
fn exam_badge_follows_extra_markers_and_shows_on_all_day_rows() {
    let mut shared = timed(12, "Sprawdzian", Child::M);
    shared.with = vec![Child::A];
    let plain = vec![all_day("Egzamin próbny"), shared];
    let exams: Vec<Event> = plain.iter().cloned().map(exam).collect();
    let v = early(&exams, DAY);
    let row_h = v.fit().row_h;
    let (fb, plain_fb) = (drawn(&v), drawn(&early(&plain, DAY)));
    let font_px = i32::from(text::px(FontId::EventTitle));
    for (row, markers) in [(0, 1), (1, 2)] {
        let cy = l::LIST_TOP + row * row_h + row_h / 2;
        let at = exam_badge_at(row_h, cy) + Point::new((markers - 1) * l::BADGE_STEP, 0);
        assert_eq!(px(&fb, at.x + 1, at.y + 1), Some(Gray4::BLACK), "row {row}");
        assert!(white_in_badge(&fb, at) > 40, "row {row}");
        let baseline = text::centre_baseline(FontId::EventTitle, cy);
        let title = |fb, from| first_title_ink_x(fb, from, baseline, font_px).unwrap();
        assert_eq!(
            title(&fb, at.x + l::BADGE + 1),
            title(&plain_fb, at.x) + l::BADGE_STEP,
            "row {row}: the title moves right by one badge step"
        );
    }
}
