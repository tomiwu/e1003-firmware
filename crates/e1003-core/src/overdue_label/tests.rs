//! Tests of the "PO TERMINIE" bar. Invented data only.

use alloc::boxed::Box;
use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::*;
use crate::contract::{Data, Date, PayStatus, Payment, Time, parse};
use crate::framebuffer::FrameBuffer;
use crate::home::Home;
use crate::payment_list::{AREA, Overlay};
use crate::slot::{SlotInput, SlotState, SlotView, draw_slot};
use crate::status::StatusIcons;

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

fn day(day: u8) -> Date {
    Date { day, ..TODAY }
}

fn pay(due: Date, status: PayStatus) -> Payment {
    Payment {
        recipient: "Szkoła Testowa".into(),
        title: "Składka testowa".into(),
        due,
        status,
        amount_gr: 1000,
        qr: None,
        qr_payload: None,
        test: false,
    }
}

/// The bar alone, as drawn at (0, 0) on a white frame.
fn template() -> Vec<Vec<Gray4>> {
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.clear(Gray4::WHITE);
    draw(&mut fb, bar_at(0, BAR_H / 2), true);
    rows(&fb, 0, 0, bar_w(), BAR_H)
}

fn rows(fb: &FrameBuffer<Box<[u8]>>, x: i32, y: i32, w: i32, h: i32) -> Vec<Vec<Gray4>> {
    (y..y + h)
        .map(|py| (x..x + w).map(|px| at(fb, px, py)).collect())
        .collect()
}

fn at(fb: &FrameBuffer<Box<[u8]>>, x: i32, y: i32) -> Gray4 {
    let p = |v: i32| u16::try_from(v).unwrap();
    fb.pixel(p(x), p(y)).unwrap()
}

/// Top-left corners of every copy of the bar in `region`.
fn find_bars(fb: &FrameBuffer<Box<[u8]>>, region: Rect) -> Vec<(i32, i32)> {
    let want = template();
    let (w, h) = (bar_w(), BAR_H);
    let mut found = Vec::new();
    for y in region.y..=region.y + region.h - h {
        for x in region.x..=region.x + region.w - w {
            let corners = [(x, y), (x + w - 1, y), (x, y + h - 1)];
            if corners
                .iter()
                .all(|&(cx, cy)| at(fb, cx, cy) == Gray4::BLACK)
                && matches(fb, x, y, &want)
            {
                found.push((x, y));
            }
        }
    }
    found
}

/// True when the frame at (`x`, `y`) holds `want`. Stops at the first other pixel.
fn matches(fb: &FrameBuffer<Box<[u8]>>, x: i32, y: i32, want: &[Vec<Gray4>]) -> bool {
    (0..)
        .zip(want)
        .all(|(dy, row)| (0..).zip(row).all(|(dx, &g)| at(fb, x + dx, y + dy) == g))
}

fn bars_for(p: &Payment) -> usize {
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.clear(Gray4::WHITE);
    draw(&mut fb, bar_at(100, 100), p.is_overdue(TODAY));
    find_bars(&fb, Rect::new(0, 0, 600, 300)).len()
}

#[test]
fn bar_is_black_with_white_text() {
    let t = template();
    let flat: Vec<Gray4> = t.into_iter().flatten().collect();
    assert!(flat.iter().filter(|&&g| g == Gray4::BLACK).count() > flat.len() / 2);
    assert!(flat.contains(&Gray4::WHITE), "white text");
}

#[test]
fn overdue_yesterday_shows_the_bar() {
    assert_eq!(bars_for(&pay(day(9), PayStatus::Pending)), 1);
}

#[test]
fn due_today_and_tomorrow_have_no_bar() {
    assert_eq!(bars_for(&pay(TODAY, PayStatus::Pending)), 0);
    assert_eq!(bars_for(&pay(day(11), PayStatus::Pending)), 0);
}

#[test]
fn paid_and_skipped_in_the_past_have_no_bar() {
    assert_eq!(bars_for(&pay(day(9), PayStatus::Paid)), 0);
    assert_eq!(bars_for(&pay(day(1), PayStatus::Skipped)), 0);
}

#[test]
fn no_bar_leaves_the_frame_unchanged() {
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.clear(Gray4::WHITE);
    assert!(!draw(&mut fb, bar_at(10, 100), false));
    assert!(fb.bytes().iter().all(|&b| b == 0xFF));
}

#[test]
fn bar_geometry() {
    let r = bar_to_right(500, 200);
    assert_eq!((r.x + r.w, r.y, r.h), (500, 200 - BAR_H / 2, BAR_H));
    let l = bar_at(40, 200);
    assert_eq!((l.x, l.y, l.w), (40, 200 - BAR_H / 2, bar_w()));
    assert_eq!(reserve(false), 0);
    assert_eq!(reserve(true), bar_w() + GAP);
    assert!(bar_w() > 2 * text::line_height(FONT).cast_signed());
}

#[test]
fn draw_left_of_returns_the_room_of_the_bar() {
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.clear(Gray4::WHITE);
    assert_eq!(draw_left_of(&mut fb, 500, 200, false), 0);
    assert!(fb.bytes().iter().all(|&b| b == 0xFF));
    assert_eq!(draw_left_of(&mut fb, 500, 200, true), reserve(true));
    let region = Rect::new(0, 0, 600, 300);
    assert_eq!(find_bars(&fb, region), [(500 - bar_w(), 200 - BAR_H / 2)]);
}

#[test]
fn draw_right_of_puts_the_bar_a_gap_after_the_text() {
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.clear(Gray4::WHITE);
    draw_right_of(&mut fb, 100, 200, false);
    assert!(fb.bytes().iter().all(|&b| b == 0xFF));
    draw_right_of(&mut fb, 100, 200, true);
    let region = Rect::new(0, 0, 600, 300);
    assert_eq!(find_bars(&fb, region), [(100 + GAP, 200 - BAR_H / 2)]);
}

fn data(name: &str) -> Data {
    let body: &[u8] = match name {
        "overdue" => include_bytes!("../../tests/fixtures/valid/payment-overdue.json"),
        _ => include_bytes!("../../tests/fixtures/valid/payment-pending.json"),
    };
    parse(body).unwrap()
}

fn home(data: &Data, overlay: Overlay) -> Home<'_> {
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
        overlay,
        hold: 0,
        icons: StatusIcons::default(),
        battery: Some(80),
        dot: false,
        source: crate::contract::DataSource::Live,
    }
}

/// The left column (collapsed card).
const LEFT: Rect = Rect::new(0, 114, 680, 1290);

fn slot_card(data: &Data) -> FrameBuffer<Box<[u8]>> {
    let h = home(data, Overlay::None);
    let mut input = h.slot_input();
    input.hide_due_card = false;
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.clear(Gray4::WHITE);
    let lower = h.right_column_layout().lower;
    draw_slot(&mut fb, SlotView::PaymentCard(0), &input, 0, lower);
    fb
}

fn slot_input_view(data: &Data) -> SlotView {
    let h = home(data, Overlay::None);
    let input: SlotInput<'_> = h.slot_input();
    crate::slot::slot_view(&input, SlotState::default())
}

/// Bars in the collapsed card, the preview, the list, the full card and the slot card.
fn bars_everywhere(name: &str) -> [usize; 5] {
    let d = data(name);
    let main = home(&d, Overlay::None);
    let shown = main.render();
    let slot = main.slot_content();
    let list = home(&d, Overlay::List { page: 0 }).render();
    let card = home(&d, Overlay::Card { index: 0 }).render();
    [
        find_bars(&shown, LEFT).len(),
        find_bars(&shown, slot).len(),
        find_bars(&list, AREA).len(),
        find_bars(&card, AREA).len(),
        find_bars(&slot_card(&d), slot).len(),
    ]
}

#[test]
fn overdue_fixture_shows_the_bar_in_every_payment_view() {
    assert_eq!(slot_input_view(&data("overdue")), SlotView::PaymentPreview);
    assert_eq!(bars_everywhere("overdue"), [1, 1, 1, 1, 1]);
}

#[test]
fn pending_fixture_shows_no_bar() {
    assert_eq!(slot_input_view(&data("pending")), SlotView::PaymentPreview);
    assert_eq!(bars_everywhere("pending"), [0; 5]);
}
