use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::calendar::month_genitive;
use crate::text::{Face, ROLES};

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
    DayListView {
        day: DAY,
        today,
        now: t(10, 30),
        events,
    }
}

/// Height of a timed row at the first step of the ladder.
const ROW_H: i32 = LADDER[0];
const TODAY_ROOM: i32 = l::LIST_BOTTOM - l::LIST_TOP;
const OTHER_ROOM: i32 = l::LIST_BOTTOM - l::LIST_TOP_OTHER_DAY;

fn fit_of(row_h: i32, all_day_h: i32, shown: usize, more: usize) -> Fit {
    Fit {
        row_h,
        all_day_h,
        shown,
        more,
    }
}

#[test]
fn ladder_uses_132_then_96_then_84() {
    assert_eq!(fit(false, 5, TODAY_ROOM), fit_of(132, 0, 5, 0));
    assert_eq!(fit(false, 6, TODAY_ROOM), fit_of(96, 0, 6, 0));
    assert_eq!(fit(false, 8, TODAY_ROOM), fit_of(96, 0, 8, 0));
    assert_eq!(fit(false, 9, TODAY_ROOM), fit_of(84, 0, 9, 0));
    assert_eq!(fit(true, 4, TODAY_ROOM), fit_of(132, 96, 4, 0));
    assert_eq!(fit(true, 7, TODAY_ROOM), fit_of(96, 96, 7, 0));
    assert_eq!(fit(true, 8, TODAY_ROOM), fit_of(84, 84, 8, 0));
    assert_eq!(fit(false, 7, OTHER_ROOM), fit_of(84, 0, 7, 0));
    assert_eq!(fit(false, 0, TODAY_ROOM), fit_of(132, 0, 0, 0));
}

#[test]
fn rows_that_do_not_fit_at_84_give_a_more_row() {
    assert_eq!(fit(false, 12, TODAY_ROOM), fit_of(84, 0, 8, 4));
    assert_eq!(fit(true, 9, TODAY_ROOM), fit_of(84, 84, 7, 2));
    assert_eq!(fit(false, 10, OTHER_ROOM), fit_of(84, 0, 6, 4));
    assert_eq!(
        fit(false, 3, 0),
        fit_of(84, 0, 0, 3),
        "no room: only the count"
    );
}

#[test]
fn every_fit_stays_in_the_room_and_shows_all_it_can() {
    for room in [TODAY_ROOM, OTHER_ROOM] {
        for all_day in [false, true] {
            for timed in 0..40 {
                let f = fit(all_day, timed, room);
                let rows = f.shown + usize::from(f.more > 0);
                let used = f.all_day_h + i32::try_from(rows).unwrap() * f.row_h;
                assert!(used <= room, "{room} {all_day} {timed}");
                assert_eq!(f.shown + f.more, timed);
                assert!(f.more == 0 || f.row_h == 84, "+N only at the last step");
                let slots = usize::try_from((room - f.all_day_h) / 84).unwrap();
                assert!(f.more == 0 || rows == slots, "all rows that fit at 84 show");
                let total = timed + usize::from(all_day);
                if room == TODAY_ROOM {
                    let visible = rows + usize::from(all_day);
                    assert!(visible >= total.min(8), "{all_day} {timed}");
                }
            }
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

fn d(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

#[test]
fn header_text_uses_weekday_comma_day_and_month_genitive() {
    assert_eq!(header_text(d(2026, 11, 13)), "Piątek, 13 listopada");
    assert_eq!(header_text(d(2026, 11, 11)), "Środa, 11 listopada");
    assert_eq!(header_text(d(2026, 1, 1)), "Czwartek, 1 stycznia");
}

#[test]
fn month_genitive_covers_every_month() {
    const EXPECTED: [&str; 12] = [
        "stycznia",
        "lutego",
        "marca",
        "kwietnia",
        "maja",
        "czerwca",
        "lipca",
        "sierpnia",
        "września",
        "października",
        "listopada",
        "grudnia",
    ];
    for (i, name) in EXPECTED.iter().enumerate() {
        let month = u8::try_from(i + 1).unwrap();
        assert_eq!(month_genitive(month), *name);
        let sample = d(2026, month, 15);
        assert!(
            header_text(sample).ends_with(name),
            "{}",
            header_text(sample)
        );
    }
}

#[test]
fn day_header_font_is_at_least_56_and_bold_or_semibold() {
    let role = &ROLES[FontId::DayHeader as usize];
    assert!(role.px >= 56, "DayHeader size is {}", role.px);
    assert!(matches!(
        role.face,
        Face::SansBold | Face::SansSemiBold | Face::SerifBold
    ));
}

#[test]
fn today_has_no_date_header() {
    let fb = drawn(&view(&[], DAY));
    let h = l::DAY_HEADER;
    assert_ne!(px(&fb, 1830, h.y + h.h / 2), Some(HEADER_BG));
    assert_eq!(px(&fb, 1830, l::LIST_TOP + 5), Some(Gray4::WHITE));
}

#[test]
fn selected_day_header_is_black_and_large() {
    let events = vec![timed(8, "m", Child::M)];
    let fb = drawn(&view(&events, Date { day: 1, ..DAY }));
    let role = &ROLES[FontId::DayHeader as usize];
    assert!(role.px >= 56);
    let label = header_text(DAY);
    assert!(
        label.chars().all(|c| text::has_glyph(FontId::DayHeader, c)),
        "{label}"
    );
    let h = l::DAY_HEADER;
    let base = text::centre_baseline(FontId::DayHeader, h.centre().1);
    let font_px = i32::from(text::px(FontId::DayHeader));
    let band_top = base - font_px * 3 / 4;
    let band_bottom = base + font_px / 4;
    let header_ink: Vec<Gray4> = (h.x..h.x + h.w)
        .flat_map(|x| (band_top..band_bottom).map(move |y| (x, y)))
        .filter_map(|(x, y)| px(&fb, x, y))
        .filter(|c| *c != Gray4::WHITE && *c != HEADER_BG)
        .collect();
    assert!(!header_ink.is_empty(), "header text must draw ink");
    let bg = HEADER_BG.luma();
    assert!(
        header_ink.iter().all(|c| c.luma() < bg),
        "header ink must be darker than the header background"
    );
    assert!(
        header_ink.iter().any(|c| c.luma() <= 4),
        "header must include solid black pixels"
    );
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
    assert!(
        EMPTY_TEXT
            .chars()
            .all(|c| text::has_glyph(FontId::EventTitle, c))
    );
    assert!("MAT".chars().all(|c| text::has_glyph(FontId::Badge, c)));
    assert!(text::has_glyph(FontId::AllDay, '·'));
}

fn drawn(v: &DayListView<'_>) -> FrameBuffer<alloc::boxed::Box<[u8]>> {
    let mut fb = FrameBuffer::new_boxed();
    v.draw(&mut fb);
    fb
}

fn px(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, x: i32, y: i32) -> Option<Gray4> {
    fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?)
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
fn other_day_has_a_header_and_rows_below_it() {
    let events = vec![timed(8, "m", Child::M)];
    let fb = drawn(&view(&events, Date { day: 1, ..DAY }));
    assert_eq!(px(&fb, 1830, 120), Some(HEADER_BG));
    assert_eq!(px(&fb, 1830, 210), Some(Gray4::BLACK), "header line");
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP_OTHER_DAY + ROW_H - 1),
        Some(SEPARATOR)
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

/// A view of today after all events: no "now" row.
fn late(events: &[Event], today: Date) -> DayListView<'_> {
    DayListView {
        now: t(23, 30),
        ..view(events, today)
    }
}

#[test]
fn dense_day_fits_on_one_page_without_a_pager() {
    let nine: Vec<Event> = (8..17).map(|h| timed(h, "e", Child::A)).collect();
    let fb = drawn(&late(&nine, DAY));
    assert!(
        separator_rows(&fb, l::LIST_TOP, 84, 9),
        "nine rows of 84 px"
    );
    assert_eq!(old_pager_ink(&fb), 0);
    let six: Vec<Event> = (8..14).map(|h| timed(h, "e", Child::A)).collect();
    let fb = drawn(&late(&six, DAY));
    assert!(separator_rows(&fb, l::LIST_TOP, 96, 6), "six rows of 96 px");
}

#[test]
fn rows_that_do_not_fit_end_with_a_more_row() {
    let many: Vec<Event> = (6..18).map(|h| timed(h, "e", Child::A)).collect();
    let fb = drawn(&late(&many, DAY));
    assert!(separator_rows(&fb, l::LIST_TOP, 84, 8), "eight event rows");
    let more = Rect::new(l::RIGHT_X, l::LIST_TOP + 8 * 84, l::RIGHT_W, 84);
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
    let fb = drawn(&late(&events, DAY));
    assert_eq!(px(&fb, 1830, l::LIST_TOP + 84 - 1), Some(Gray4::BLACK));
    assert!(separator_rows(&fb, l::LIST_TOP + 84, 84, 8));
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
    }
}

#[test]
fn shared_row_draws_two_markers_and_title_after_the_second() {
    let mut event = timed(15, "Wspólne", Child::M);
    event.with = vec![Child::A];
    let fb = drawn(&late(&[event], DAY));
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
    let v = late(&events, DAY);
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
