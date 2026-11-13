//! Geometry tests for the collapsed left column.

use alloc::string::String;

use super::{QR_BOX_MIN, QR_BOX_TARGET, draw};
use crate::contract::{Date, PayStatus, Payment};
use crate::layout::{Rect, TODAY_BUTTON};
use crate::qr::tests::PAYLOAD;
use crate::qr::{self, FILL_MIN_PERCENT, drawn_side};
use crate::text::{self, Face, FontId, ROLES};

fn sample_payment() -> Payment {
    Payment {
        recipient: "R".into(),
        title: "Składka testowa".into(),
        due: Date {
            year: 2031,
            month: 3,
            day: 10,
        },
        status: PayStatus::Pending,
        amount_gr: 24_500,
        qr: None,
        qr_payload: Some(String::from(PAYLOAD)),
    }
}

fn long_title_payment() -> Payment {
    let mut pay = sample_payment();
    pay.title = "Bardzo długa składka testowa na dwa wiersze".into();
    pay
}

fn rects_disjoint(a: Rect, b: Rect) -> bool {
    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y
}

#[test]
fn collapsed_blocks_do_not_overlap_today_button() {
    let pay = sample_payment();
    let selected = pay.due;
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    let layout = draw(&mut fb, &pay, selected, pay.due, true);
    assert!(rects_disjoint(layout.week_row, TODAY_BUTTON));
    assert!(rects_disjoint(layout.header, TODAY_BUTTON));
    if let Some(qr) = layout.qr {
        assert!(qr.x >= 28);
        assert!(qr.x + qr.w <= 651);
        assert!(rects_disjoint(qr, TODAY_BUTTON));
    }
}

#[test]
fn qr_box_is_target_when_today_button_is_not_reserved() {
    let pay = sample_payment();
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    let layout = draw(&mut fb, &pay, pay.due, pay.due, false);
    let qr = layout.qr.expect("QR");
    assert_eq!(qr.w, i32::from(QR_BOX_TARGET));
    assert_eq!(qr.h, i32::from(QR_BOX_TARGET));
    assert!(rects_disjoint(layout.payment, qr));
    assert!(rects_disjoint(layout.header, qr));
}

#[test]
fn qr_box_stays_target_with_a_two_line_title() {
    let pay = long_title_payment();
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    // Full panel height (no today-button reserve) still fits a target QR under two title lines.
    let layout = draw(&mut fb, &pay, pay.due, pay.due, false);
    let qr = layout.qr.expect("QR");
    assert_eq!(qr.w, i32::from(QR_BOX_TARGET));
    assert!(rects_disjoint(layout.payment, qr));
    let lines = crate::slot::wrap(
        FontId::PayName,
        &pay.title,
        u32::try_from(7 * crate::layout::CELL_W).unwrap_or(0),
        2,
    );
    assert_eq!(lines.len(), 2, "fixture title must wrap to two lines");
}

#[test]
fn qr_box_is_at_least_min_when_today_button_is_reserved() {
    let pay = sample_payment();
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    let layout = draw(
        &mut fb,
        &pay,
        Date {
            year: 2031,
            month: 3,
            day: 12,
        },
        pay.due,
        true,
    );
    let qr = layout.qr.expect("QR above today button");
    assert!(qr.h >= i32::from(QR_BOX_MIN));
    assert!(qr.y + qr.h <= TODAY_BUTTON.y);
    assert!(rects_disjoint(qr, TODAY_BUTTON));
    assert!(rects_disjoint(layout.payment, qr));
}

#[test]
fn drawn_qr_fills_at_least_95_percent_of_the_box() {
    let pay = sample_payment();
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    let layout = draw(&mut fb, &pay, pay.due, pay.due, false);
    let qr = layout.qr.expect("QR");
    let box_px = u16::try_from(qr.w).unwrap();
    let matrix = qr::encode_payload(PAYLOAD).unwrap();
    let drawn = drawn_side(matrix.size(), box_px);
    let min_drawn = (u32::from(QR_BOX_TARGET) * FILL_MIN_PERCENT).div_ceil(100);
    assert!(
        u32::from(drawn) * 100 >= u32::from(box_px) * FILL_MIN_PERCENT,
        "drawn {drawn} in box {box_px}"
    );
    assert!(u32::from(drawn) >= min_drawn, "drawn {drawn}");
}

#[test]
fn do_zaplaty_role_is_sans_bold_at_least_48() {
    let role = &ROLES[FontId::PayLabel as usize];
    assert_eq!(role.id, FontId::PayLabel);
    assert_eq!(role.face, Face::SansBold);
    assert!(role.px >= 48);
    assert!(text::px(FontId::PayLabel) >= 48);
    assert!(text::has_glyph(FontId::PayLabel, 'D'));
    assert!(text::has_glyph(FontId::PayLabel, 'ł'));
}
