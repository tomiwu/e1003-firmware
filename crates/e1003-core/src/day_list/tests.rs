use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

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

fn view(events: &[Event], today: Date, page: u8) -> DayListView<'_> {
    DayListView {
        day: DAY,
        today,
        now: t(10, 30),
        events,
        page,
    }
}

#[test]
fn paginate_today_and_other_day() {
    let today = l::LIST_BOTTOM - l::LIST_TOP;
    let other = l::LIST_BOTTOM - l::LIST_TOP_OTHER_DAY;
    assert_eq!(
        paginate(false, 5, today),
        vec![Page {
            all_day: false,
            first: 0,
            count: 5
        }]
    );
    assert_eq!(paginate(false, 6, today).len(), 2);
    assert_eq!(
        paginate(true, 4, today),
        vec![Page {
            all_day: true,
            first: 0,
            count: 4
        }]
    );
    assert_eq!(
        paginate(true, 5, today).get(1),
        Some(&Page {
            all_day: false,
            first: 4,
            count: 1
        })
    );
    assert_eq!(paginate(false, 4, other).len(), 1);
    assert_eq!(
        paginate(true, 4, other),
        vec![
            Page {
                all_day: true,
                first: 0,
                count: 3
            },
            Page {
                all_day: false,
                first: 3,
                count: 1
            },
        ]
    );
    assert_eq!(paginate(false, 12, other).len(), 3);
    assert_eq!(
        paginate(false, 0, today),
        vec![Page {
            all_day: false,
            first: 0,
            count: 0
        }]
    );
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
    let v = view(&events, DAY, 0);
    let (a, tm) = v.rows();
    assert_eq!(a.len(), 1);
    let titles: Vec<&str> = tm.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, vec!["a", "b"]);
}

#[test]
fn page_after_the_last_shows_the_last() {
    let events: Vec<Event> = (6..18).map(|h| timed(h, "e", Child::A)).collect();
    let v = view(&events, DAY, 9);
    assert_eq!(v.pages().len(), 3);
    assert_eq!(v.current_page(), 2);
}

#[test]
fn pager_hit_follows_the_page() {
    let left = (l::PAGER.x + 100, l::PAGER.y + 40);
    let right = (l::PAGER.x + l::PAGER.w - 100, l::PAGER.y + 40);
    assert_eq!(
        day_list_hit(left.0, left.1, 0, 1),
        None,
        "one page: no pager"
    );
    assert_eq!(
        day_list_hit(left.0, left.1, 0, 3),
        None,
        "first page has no back"
    );
    assert_eq!(
        day_list_hit(right.0, right.1, 0, 3),
        Some(DayListTarget::NextPage)
    );
    assert_eq!(
        day_list_hit(left.0, left.1, 1, 3),
        Some(DayListTarget::PrevPage)
    );
    assert_eq!(
        day_list_hit(right.0, right.1, 2, 3),
        None,
        "last page has no forward"
    );
    assert_eq!(
        day_list_hit(right.0, l::PAGER.y - 1, 1, 3),
        None,
        "above the band"
    );
    let events: Vec<Event> = (6..18).map(|h| timed(h, "e", Child::A)).collect();
    assert_eq!(
        view(&events, DAY, 1).hit(left.0, left.1),
        Some(DayListTarget::PrevPage)
    );
}

#[test]
fn now_needs_today_and_start_before_end() {
    let events = vec![timed(10, "now", Child::A), timed(11, "later", Child::A)];
    let v = view(&events, DAY, 0);
    assert!(v.is_now(&events[0]));
    assert!(!v.is_now(&events[1]));
    let other_day = view(&events, Date { day: 1, ..DAY }, 0);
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
    let fb = drawn(&view(&events, DAY, 0));
    assert_eq!(px(&fb, 1830, l::LIST_TOP + 5), Some(LIGHT));
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP + l::ROW_H - 1),
        Some(Gray4::WHITE)
    );
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP + 2 * l::ROW_H - 1),
        Some(SEPARATOR)
    );
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP + l::ROW_H + 5),
        Some(Gray4::WHITE)
    );
}

#[test]
fn badges_follow_spec_5() {
    let events = vec![
        timed(8, "m", Child::M),
        timed(9, "a", Child::A),
        timed(12, "t", Child::T),
    ];
    let fb = drawn(&view(&events, DAY, 0));
    let corner = |row: i32| {
        let y = l::LIST_TOP + row * l::ROW_H + (l::ROW_H - l::BADGE) / 2;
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
    let fb = drawn(&view(&events, Date { day: 1, ..DAY }, 0));
    assert_eq!(px(&fb, 1830, 120), Some(HEADER_BG));
    assert_eq!(px(&fb, 1830, 210), Some(Gray4::BLACK), "header line");
    assert_eq!(
        px(&fb, 1830, l::LIST_TOP_OTHER_DAY + l::ROW_H - 1),
        Some(SEPARATOR)
    );
}

#[test]
fn pager_shows_only_with_two_pages() {
    let few: Vec<Event> = (8..11).map(|h| timed(h, "e", Child::A)).collect();
    let fb = drawn(&view(&few, DAY, 0));
    assert_eq!(px(&fb, 1000, l::PAGER.y + 1), Some(Gray4::WHITE));
    let many: Vec<Event> = (6..18).map(|h| timed(h, "e", Child::A)).collect();
    let fb = drawn(&view(&many, DAY, 0));
    assert_eq!(px(&fb, 1000, l::PAGER.y + 1), Some(Gray4::BLACK));
    assert_eq!(
        px(&fb, l::PAGER.x + l::MARGIN, l::PAGER.y + 48),
        Some(Gray4::WHITE),
        "no back button"
    );
    assert_eq!(
        px(
            &fb,
            l::PAGER.x + l::PAGER.w - l::MARGIN - 1,
            l::PAGER.y + 48
        ),
        Some(Gray4::BLACK)
    );
}
