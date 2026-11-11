//! Geometry tests for the collapsed left column.

use alloc::string::String;

use super::draw;
use crate::contract::{Date, PayStatus, Payment};
use crate::layout::{Rect, TODAY_BUTTON};
use crate::qr::tests::PAYLOAD;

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

fn rects_disjoint(a: Rect, b: Rect) -> bool {
    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y
}

#[test]
fn collapsed_blocks_do_not_overlap_today_button() {
    let pay = sample_payment();
    let selected = pay.due;
    let mut fb = crate::framebuffer::FrameBuffer::new_boxed();
    let layout = draw(&mut fb, &pay, selected, true);
    assert!(rects_disjoint(layout.week_row, TODAY_BUTTON));
    assert!(rects_disjoint(layout.header, TODAY_BUTTON));
    if let Some(qr) = layout.qr {
        assert!(qr.x >= 28);
        assert!(qr.x + qr.w <= 651);
        assert!(rects_disjoint(qr, TODAY_BUTTON));
    }
}
