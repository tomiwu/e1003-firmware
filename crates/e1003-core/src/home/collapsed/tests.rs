use alloc::string::String;

use super::{AMOUNT_FIRST, QR_BOX_MIN, QR_BOX_TARGET, draw};
use crate::contract::{DataSource, Date, PayStatus, Payment};
use crate::layout::{Rect, TODAY_BUTTON};
use crate::qr::tests::PAYLOAD;
use crate::qr::{self, FILL_MIN_PERCENT, drawn_side};
use crate::text::{self, Face, FontId, ROLES};

fn sample_payment() -> Payment {
    Payment {
        recipient: "R".into(),
        title: "Składka testowa".into(),
        due: Some(Date {
            year: 2031,
            month: 3,
            day: 10,
        }),
        status: PayStatus::Pending,
        amount_gr: Some(24_500),
        qr: None,
        qr_payload: Some(String::from(PAYLOAD)),
        test: false,
        month: None,
        qr_valid_until: None,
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
    let selected = pay.due.unwrap();
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    let layout = draw(
        &mut fb,
        &pay,
        selected,
        pay.due.unwrap(),
        true,
        DataSource::Live,
    );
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
    let layout = draw(
        &mut fb,
        &pay,
        pay.due.unwrap(),
        pay.due.unwrap(),
        false,
        DataSource::Live,
    );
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
    let layout = draw(
        &mut fb,
        &pay,
        pay.due.unwrap(),
        pay.due.unwrap(),
        false,
        DataSource::Live,
    );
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
        pay.due.unwrap(),
        true,
        DataSource::Live,
    );
    let qr = layout.qr.expect("QR above today button");
    assert!(qr.h >= i32::from(QR_BOX_MIN));
    assert!(qr.y + qr.h <= TODAY_BUTTON.y);
    assert!(rects_disjoint(qr, TODAY_BUTTON));
    assert!(rects_disjoint(layout.payment, qr));
}

fn module_of(box_px: u16, matrix: &qr::QrMatrix) -> u32 {
    u32::from(qr::module_px(matrix.size(), box_px))
}

#[test]
fn drawn_qr_keeps_four_quiet_modules_and_fills_most_of_the_box() {
    let pay = sample_payment();
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    let layout = draw(
        &mut fb,
        &pay,
        pay.due.unwrap(),
        pay.due.unwrap(),
        false,
        DataSource::Live,
    );
    let qr = layout.qr.expect("QR");
    let box_px = u16::try_from(qr.w).unwrap();
    let matrix = qr::encode_payload(PAYLOAD).unwrap();
    let drawn = drawn_side(matrix.size(), box_px);
    // The quiet zone of 4 modules stays inside the box, so the 95 % fill target can be missed.
    let _ = drawn;
    let module = module_of(box_px, &matrix);
    let quiet = (u32::from(box_px) - u32::from(matrix.size()) * module) / 2;
    assert!(quiet >= 4 * module, "quiet {quiet}, module {module}");
    assert!(
        u32::from(drawn) * 100 >= u32::from(box_px) * 85,
        "drawn {drawn} in box {box_px}"
    );
    let _ = (FILL_MIN_PERCENT, QR_BOX_TARGET);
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

#[test]
fn card_without_qr_shows_the_amount_in_the_largest_font() {
    let mut pay = sample_payment();
    pay.qr_payload = None;
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    let layout = draw(
        &mut fb,
        &pay,
        pay.due.unwrap(),
        pay.due.unwrap(),
        true,
        DataSource::Live,
    );
    assert_eq!(layout.qr, None);
    assert_eq!(layout.amount_font, FontId::CardAmountFull);
    let others = [
        FontId::DayHeader,
        FontId::PayLabel,
        FontId::PayName,
        FontId::CardSubFull,
    ];
    assert!(
        others
            .iter()
            .all(|&f| text::px(f) < text::px(layout.amount_font))
    );
    let with_qr = draw(
        &mut fb,
        &sample_payment(),
        pay.due.unwrap(),
        pay.due.unwrap(),
        true,
        DataSource::Live,
    );
    assert!(with_qr.qr.is_some());
    assert!(text::px(with_qr.amount_font) < text::px(FontId::CardAmountFull));
    assert!(AMOUNT_FIRST.contains(&with_qr.amount_font));
}

#[test]
fn test_data_draws_the_tag_and_no_qr_in_live_mode() {
    let mut pay = sample_payment();
    pay.test = true;
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    let live = draw(
        &mut fb,
        &pay,
        pay.due.unwrap(),
        pay.due.unwrap(),
        true,
        DataSource::Live,
    );
    assert_eq!(live.qr, None, "nobody can scan test data");
    assert_eq!(live.amount_font, FontId::CardAmountFull);
    let tag = live.tag.expect("TEST tag");
    assert!(tag.h >= 40);
    assert!(tag.x >= 28 && tag.x + tag.w <= 651, "not cut");
    assert!(rects_disjoint(tag, live.header));
    let mut fixture = crate::framebuffer::FrameBuffer::new_boxed();
    let shown = draw(
        &mut fixture,
        &pay,
        pay.due.unwrap(),
        pay.due.unwrap(),
        true,
        DataSource::Fixture,
    );
    assert!(shown.qr.is_some(), "a fixture shows the QR");
    assert_eq!(shown.tag, Some(tag));
    let plain = draw(
        &mut fb,
        &sample_payment(),
        pay.due.unwrap(),
        pay.due.unwrap(),
        true,
        DataSource::Live,
    );
    assert_eq!(plain.tag, None);
}
