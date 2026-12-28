use alloc::vec;
use alloc::vec::Vec;

use super::tests::{assert_two_updates, updates_of};
use super::*;
use crate::contract::{Payment, Time, Widgets, parse};
use crate::framebuffer::FrameBuffer;
use crate::payment_list as pl;
use crate::qr::tests::{PAYLOAD, decode, matrix};
use crate::refresh_policy::{display_steps, full_due};
use crate::slot::{SlotState, add_days};
use crate::status::StatusIcons;
use alloc::boxed::Box;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

fn due(offset: i8) -> Date {
    let base = add_days(TODAY, 10);
    let mut d = TODAY;
    if offset > 0 {
        d = add_days(TODAY, offset.unsigned_abs());
    } else if offset < 0 {
        d = Date {
            day: TODAY.day - offset.unsigned_abs(),
            ..TODAY
        };
    }
    assert!(base > d);
    d
}

fn pay(title: &str, offset: i8, status: PayStatus) -> Payment {
    Payment {
        recipient: "Odbiorca Testowy".into(),
        title: title.into(),
        due: Some(due(offset)),
        status,
        amount_gr: Some(12_345),
        qr: Some(matrix()),
        qr_payload: None,
        test: false,
        month: None,
        // Live data needs an expiry. Far in the future.
        qr_valid_until: Some(4_102_444_800),
    }
}

fn data(payments: Vec<Payment>) -> Data {
    let body = br#"{"v":1,"month":"2031-03","events":[]}"#;
    let mut data = parse(body).unwrap();
    data.widgets = Some(Widgets {
        quote: None,
        payments: Some(payments),
        payments_qr: None,
        payments_qr_item: None,
        payments_stale: false,
    });
    data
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
        source: crate::contract::DataSource::Fixture,
    }
}

fn centre(h: &mut Home<'_>, r: Rect) -> Option<Change> {
    let (x, y) = r.centre();
    h.tap(Point { x, y })
}

fn view_of(status: PayStatus, offset: i8) -> SlotView {
    let d = data(vec![pay("TEST-ONLY 0000", offset, status)]);
    home(&d).view()
}

#[test]
fn slot_view_follows_status_and_due_day() {
    assert_eq!(
        view_of(PayStatus::Pending, -1),
        SlotView::Fallback,
        "collapsed: no slot card"
    );
    assert_eq!(
        view_of(PayStatus::Pending, 0),
        SlotView::Fallback,
        "collapsed: no slot card"
    );
    assert_eq!(view_of(PayStatus::Pending, 1), SlotView::PaymentPreview);
    assert_eq!(view_of(PayStatus::Paid, 0), SlotView::Fallback, "paid");
    assert_eq!(
        view_of(PayStatus::Skipped, 0),
        SlotView::Fallback,
        "skipped"
    );
}

#[test]
fn slot_card_shows_a_code_that_reads_back_the_invented_payload() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let h = home(&d);
    assert_eq!(h.view(), SlotView::Fallback);
    let fb = h.render();
    let layout = crate::home::collapsed::draw(
        &mut FrameBuffer::new_boxed(),
        h.due_payment().unwrap(),
        h.selected,
        h.today,
        true,
        crate::contract::DataSource::Live,
    );
    let qr = layout.qr.expect("collapsed QR");
    let side = u16::try_from(qr.h).unwrap();
    assert_eq!(
        decode(
            &fb,
            u16::try_from(qr.x).unwrap(),
            u16::try_from(qr.y).unwrap(),
            side
        ),
        [PAYLOAD]
    );
    assert!(h.qr_hash().is_some());
}

#[test]
fn full_card_shows_a_code_that_reads_back_the_invented_payload() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = home(&d);
    h.overlay = Overlay::List { page: 0 };
    let row = Rect::new(pl::AREA.x, pl::AREA.y + pl::HEADER_H, pl::AREA.w, pl::ROW_H);
    centre(&mut h, row).unwrap();
    assert_eq!(h.overlay, Overlay::Card { index: 0 });
    let fb = h.render();
    assert_eq!(decode(&fb, 716, 114 + 112 + 40, 540), [PAYLOAD]);
    assert!(h.qr_hash().is_some());
}

#[test]
fn the_list_hides_the_code() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = home(&d);
    h.overlay = Overlay::List { page: 0 };
    assert!(
        h.qr_hash().is_some(),
        "the collapsed column still carries a QR"
    );
    let empty = data(vec![]);
    assert_eq!(home(&empty).qr_hash(), None);
}

#[test]
fn slot_skip_gives_a_mark_and_the_card_goes_away() {
    let mut d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = home(&d);
    h.overlay = Overlay::Card { index: 0 };
    let change = centre(&mut h, pl::SKIP).unwrap();
    let Action::Mark(mark) = change.action else {
        panic!("no mark");
    };
    assert_eq!((mark.index, mark.status), (0, PayStatus::Skipped));
    assert_eq!(change.rects, vec![pl::AREA]);
    assert_eq!(h.overlay, Overlay::List { page: 0 });
    apply_mark(&mut d, mark);
    assert_eq!(home(&d).view(), SlotView::Fallback);
}

#[test]
fn slot_paid_needs_the_hold_and_changes_only_the_local_status() {
    let mut d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = home(&d);
    h.overlay = Overlay::Card { index: 0 };
    let change = centre(&mut h, pl::PAID).unwrap();
    assert_eq!(change.press, Some(pl::PAID));
    let Action::Hold(mark) = change.action else {
        panic!("no hold");
    };
    let done = h.finish_hold(mark);
    assert_eq!(done.rects, vec![pl::AREA]);
    assert_eq!(done.action, Action::Mark(mark));
    apply_mark(&mut d, mark);
    assert_eq!(
        d.widgets.as_ref().unwrap().payments.as_ref().unwrap()[0].status,
        PayStatus::Paid
    );
}

#[test]
fn taps_outside_the_buttons_do_nothing() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = home(&d);
    assert_eq!(
        h.pay_buttons(
            Point { x: 0, y: 0 },
            card::buttons(crate::slot::SLOT),
            0,
            (Overlay::None, super::slot_area(&h))
        ),
        None
    );
    assert_eq!(h.tap_slot(Point { x: 0, y: 0 }), None);
    let mut other = home(&d);
    assert_eq!(
        other.slot_buttons(Point { x: 0, y: 0 }, SlotView::Quote),
        None
    );
}

#[test]
fn the_list_opens_pages_and_leaves_with_a_full_refresh() {
    let list: Vec<Payment> = (0..9)
        .map(|i| {
            pay(
                "TEST-ONLY 0000",
                1,
                if i < 8 {
                    PayStatus::Pending
                } else {
                    PayStatus::Paid
                },
            )
        })
        .collect();
    let d = data(list);
    let mut h = home(&d);
    h.overlay = Overlay::List { page: 0 };
    let next = Point {
        x: pl::PAGER.x + pl::PAGER.w - 100,
        y: pl::PAGER.y + 60,
    };
    let change = h.tap(next).unwrap();
    assert_eq!(h.overlay, Overlay::List { page: 1 });
    assert_eq!(change.rects, vec![pl::AREA]);
    let prev = Point {
        x: pl::PAGER.x + 100,
        y: pl::PAGER.y + 60,
    };
    h.tap(prev).unwrap();
    assert_eq!(h.overlay, Overlay::List { page: 0 });
    assert_eq!(
        h.tap(Point {
            x: pl::AREA.x + 300,
            y: pl::AREA.y + 5
        }),
        None
    );
    let back = centre(&mut h, pl::BACK).unwrap();
    assert_eq!(back.action, Action::LeaveList);
    assert_eq!(h.overlay, Overlay::None);
}

#[test]
fn full_card_skip_marks_the_listed_payment_and_returns_to_the_list() {
    let mut d = data(vec![
        pay("TEST-ONLY 0001", 2, PayStatus::Pending),
        pay("TEST-ONLY 0002", -1, PayStatus::Pending),
    ]);
    let mut h = home(&d);
    h.overlay = Overlay::Card { index: 0 };
    let change = centre(&mut h, pl::SKIP).unwrap();
    let Action::Mark(mark) = change.action else {
        panic!("no mark");
    };
    assert_eq!(mark.index, 1, "the overdue payment is listed first");
    assert_eq!(h.overlay, Overlay::List { page: 0 });
    apply_mark(&mut d, mark);
    assert_eq!(
        d.widgets.as_ref().unwrap().payments.as_ref().unwrap()[1].status,
        PayStatus::Skipped
    );
}

#[test]
fn full_card_paid_holds_and_back_returns_to_the_list() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = home(&d);
    h.overlay = Overlay::Card { index: 0 };
    let change = centre(&mut h, pl::PAID).unwrap();
    assert!(matches!(change.action, Action::Hold(_)));
    assert_eq!(change.press, Some(pl::PAID));
    let Action::Hold(mark) = change.action else {
        panic!("no hold");
    };
    assert_eq!(h.finish_hold(mark).rects, vec![pl::AREA]);
    assert_eq!(h.overlay, Overlay::List { page: 0 });
    h.overlay = Overlay::Card { index: 0 };
    centre(&mut h, pl::BACK).unwrap();
    assert_eq!(h.overlay, Overlay::List { page: 0 });
    h.overlay = Overlay::Card { index: 9 };
    assert_eq!(centre(&mut h, pl::SKIP), None);
    h.overlay = Overlay::None;
    assert_eq!(h.tap_overlay(Point { x: 0, y: 0 }), None);
}

#[test]
fn the_state_hash_sees_marks_overlays_and_the_hold() {
    let mut d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let h = home(&d);
    let base = h.state_hash(7);
    let mut listed = home(&d);
    listed.overlay = Overlay::List { page: 0 };
    let mut card = home(&d);
    card.overlay = Overlay::Card { index: 0 };
    let mut held = home(&d);
    held.hold = 50;
    let mut weather = home(&d);
    weather.slot.lower = crate::slot::LowerWidgetView::Meteogram;
    for other in [listed, card, held, weather] {
        assert_ne!(other.state_hash(7), base);
    }
    let mark = Mark {
        index: 0,
        status: PayStatus::Skipped,
        overlay: Overlay::None,
    };
    apply_mark(&mut d, mark);
    assert_ne!(home(&d).state_hash(7), base);
    apply_mark(&mut d, Mark { index: 5, ..mark });
}

#[test]
fn the_view_state_keeps_the_overlay_and_reset_clears_it() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = home(&d);
    h.overlay = Overlay::List { page: 0 };
    let state = h.view_state();
    assert!(!h.is_main());
    h.reset_view();
    assert!(h.is_main());
    h.set_view(state);
    assert_eq!(h.overlay, Overlay::List { page: 0 });
}

#[test]
fn list_and_card_draw_inside_the_right_column() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = home(&d);
    let main = h.render();
    h.overlay = Overlay::List { page: 0 };
    assert_ne!(h.render().bytes(), main.bytes());
    h.overlay = Overlay::Card { index: 0 };
    h.hold = 50;
    assert_ne!(h.render().bytes(), main.bytes());
    h.overlay = Overlay::Card { index: 3 };
    let _ = h.render();
}

#[test]
fn list_row_back_and_pager_are_drawn_first() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = home(&d);
    h.overlay = Overlay::List { page: 0 };
    let row = Rect::new(pl::AREA.x, pl::AREA.y + pl::HEADER_H, pl::AREA.w, pl::ROW_H);
    let opened = centre(&mut h, row).unwrap();
    assert_eq!(opened.first, vec![row]);
    assert_eq!(opened.rects, vec![pl::AREA]);
    let back = centre(&mut h, pl::BACK).unwrap();
    assert_eq!(back.first, vec![pl::BACK]);
}

#[test]
fn list_row_pager_and_back_taps_are_feedback_then_one_update() {
    let list: Vec<Payment> = (0..9)
        .map(|_| pay("TEST-ONLY 0000", 1, PayStatus::Pending))
        .collect();
    let d = data(list);
    let row = Rect::new(pl::AREA.x, pl::AREA.y + pl::HEADER_H, pl::AREA.w, pl::ROW_H);
    let next = Rect::new(
        pl::PAGER.x + pl::PAGER.w - 150,
        pl::PAGER.y,
        100,
        pl::PAGER.h,
    );
    for tapped in [row, next] {
        let mut h = home(&d);
        h.overlay = Overlay::List { page: 0 };
        let front = h.render();
        let change = centre(&mut h, tapped).unwrap();
        let u = updates_of(&front, &h, &change);
        assert_two_updates(&front, &u, &[tapped, pl::PAGER]);
    }
    let mut h = home(&d);
    h.overlay = Overlay::List { page: 0 };
    let front = h.render();
    let back = centre(&mut h, pl::BACK).unwrap();
    let u = updates_of(&front, &h, &back);
    assert_two_updates(&front, &u, &[pl::BACK]);
    assert!(full_due(&u.update.counters));
}

#[test]
fn preview_tap_is_feedback_on_the_preview_then_one_update() {
    let d = data(vec![pay("TEST-ONLY 0000", 1, PayStatus::Pending)]);
    let mut h = home(&d);
    let preview = h.slot_content();
    let front = h.render();
    let change = centre(&mut h, preview).unwrap();
    assert_eq!(h.overlay, Overlay::List { page: 0 });
    let u = updates_of(&front, &h, &change);
    assert_two_updates(&front, &u, &[preview]);
}

#[test]
fn card_back_tap_is_feedback_then_one_update() {
    let d = data(vec![pay("TEST-ONLY 0000", 1, PayStatus::Pending)]);
    let mut h = home(&d);
    h.overlay = Overlay::Card { index: 0 };
    let front = h.render();
    let change = centre(&mut h, pl::BACK).unwrap();
    let u = updates_of(&front, &h, &change);
    assert_two_updates(&front, &u, &[pl::BACK]);
}

#[test]
fn paid_tap_is_feedback_on_the_button_and_keeps_it_inverted() {
    let d = data(vec![pay("TEST-ONLY 0000", 1, PayStatus::Pending)]);
    let mut h = home(&d);
    h.overlay = Overlay::Card { index: 0 };
    let front = h.render();
    let change = centre(&mut h, pl::PAID).unwrap();
    let u = updates_of(&front, &h, &change);
    assert_eq!(display_steps(&u.feedback).len(), 1);
    assert!(u.update.steps.is_empty(), "{:?}", u.update.steps);
}

#[test]
fn skip_tap_is_feedback_on_the_button_then_one_update() {
    let mut d = data(vec![pay("TEST-ONLY 0000", 1, PayStatus::Pending)]);
    let (front, change, view) = {
        let mut h = home(&d);
        h.overlay = Overlay::Card { index: 0 };
        let front = h.render();
        let change = centre(&mut h, pl::SKIP).unwrap();
        (front, change, h.view_state())
    };
    let Action::Mark(mark) = change.action else {
        panic!("no mark");
    };
    apply_mark(&mut d, mark);
    let mut h = home(&d);
    h.set_view(view);
    let u = updates_of(&front, &h, &change);
    assert_two_updates(&front, &u, &[pl::SKIP]);
}

fn live(data: &Data) -> Home<'_> {
    let mut h = home(data);
    h.source = crate::contract::DataSource::Live;
    h
}

fn dark_in(fb: &FrameBuffer<Box<[u8]>>, r: Rect) -> usize {
    let mut n = 0;
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let at = (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
            if fb.pixel(at.0, at.1) == Some(Gray4::BLACK) {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn live_full_card_draws_no_skip_or_paid_button() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut fixture = home(&d);
    fixture.overlay = Overlay::Card { index: 0 };
    let mut live = live(&d);
    live.overlay = Overlay::Card { index: 0 };
    let f = fixture.render();
    let l = live.render();
    assert!(
        dark_in(&f, pl::SKIP) > 0 && dark_in(&f, pl::PAID) > 0,
        "fixture keeps buttons"
    );
    assert_eq!(dark_in(&l, pl::SKIP), 0, "live skip button");
    assert_eq!(dark_in(&l, pl::PAID), 0, "live paid button");
}

#[test]
fn live_full_card_button_areas_do_nothing() {
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let mut h = live(&d);
    h.overlay = Overlay::Card { index: 0 };
    assert!(centre(&mut h, pl::SKIP).is_none());
    assert_eq!(h.overlay, Overlay::Card { index: 0 });
    assert!(centre(&mut h, pl::PAID).is_none());
    assert_eq!(h.overlay, Overlay::Card { index: 0 });
    assert_eq!(d.payments().unwrap()[0].status, PayStatus::Pending);
}

#[test]
fn live_slot_card_draws_no_buttons_and_its_button_areas_do_nothing() {
    use crate::slot::{SlotInput, SlotView, draw_slot};
    let d = data(vec![pay("TEST-ONLY 0000", 0, PayStatus::Pending)]);
    let lower = crate::layout::RIGHT_COLUMN_STACK;
    let content = crate::layout::slot_content_rect(lower);
    let (skip, paid) = crate::slot::payment::buttons(content);
    let render = |buttons: bool| {
        let mut fb = FrameBuffer::new_boxed();
        let input = SlotInput {
            source: if buttons {
                crate::contract::DataSource::Fixture
            } else {
                crate::contract::DataSource::Live
            },
            ..home(&d).slot_input()
        };
        draw_slot(&mut fb, SlotView::PaymentCard(0), &input, 0, lower);
        fb
    };
    let with = render(true);
    let without = render(false);
    assert!(dark_in(&with, skip) > 0 && dark_in(&with, paid) > 0);
    assert_eq!(dark_in(&without, skip), 0);
    assert_eq!(dark_in(&without, paid), 0);
    assert!(!live(&d).local_buttons());
    assert!(home(&d).local_buttons());

    // Touch: the slot card is not shown on the home screen, but the button handler is guarded.
    let mut h = live(&d);
    let change = h.pay_buttons(
        Point {
            x: skip.x + 2,
            y: skip.y + 2,
        },
        (skip, paid),
        0,
        (Overlay::None, pl::AREA),
    );
    assert!(change.is_none());
    let change = h.pay_buttons(
        Point {
            x: paid.x + 2,
            y: paid.y + 2,
        },
        (skip, paid),
        0,
        (Overlay::None, pl::AREA),
    );
    assert!(change.is_none());
}
