//! Left column of mockup B: day header, payment text and QR below the week row.

#[cfg(test)]
mod tests;

use alloc::format;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{Date, Payment};
use crate::day_list::weekday_name;
use crate::framebuffer::FrameBuffer;
use crate::layout::{self as l, Rect};
use crate::qr::{self, draw_qr};
use crate::slot::{format_amount, wrap};
use crate::text::{self, Align, FontId};

/// Target QR square in px (mockup B).
pub const QR_BOX_TARGET: u16 = 520;
/// Smallest QR when the today button takes space (35 mm).
pub const QR_BOX_MIN: u16 = 313;
const COL_X: i32 = l::GRID_X;
const COL_W: i32 = 7 * l::CELL_W;
const CX: i32 = COL_X + COL_W / 2;
const WEEK_BOTTOM: i32 = l::GRID_Y + l::CELL_H;
const PAYMENT_TOP: i32 = 568;
const QR_GAP: i32 = 20;
const PANEL_BOTTOM: i32 = 1404 - 28;

/// Layout rectangles for overlap tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollapsedLayout {
    /// One week row.
    pub week_row: Rect,
    /// Selected-day header.
    pub header: Rect,
    /// Payment copy block.
    pub payment: Rect,
    /// QR white square, when drawn.
    pub qr: Option<Rect>,
}

/// Builds layout boxes from the last painted line and the QR choice.
#[must_use]
pub fn layout(
    selected: Date,
    text_bottom: i32,
    qr: Option<Rect>,
    shows_today: bool,
) -> CollapsedLayout {
    let header = Rect::new(COL_X, WEEK_BOTTOM + 8, COL_W, 564 - WEEK_BOTTOM - 8);
    let payment = Rect::new(COL_X, PAYMENT_TOP, COL_W, text_bottom - PAYMENT_TOP);
    let week_row = Rect::new(l::GRID_X, l::GRID_Y, COL_W, l::CELL_H);
    let _ = (selected, shows_today);
    CollapsedLayout {
        week_row,
        header,
        payment,
        qr,
    }
}

/// Paints the header, payment block and QR. Returns the layout metrics.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    payment: &Payment,
    selected: Date,
    shows_today_button: bool,
) -> CollapsedLayout {
    draw_day_header(fb, selected);
    let text_bottom = draw_payment(fb, payment);
    let qr = draw_qr_block(fb, payment, text_bottom, shows_today_button);
    layout(selected, text_bottom, qr, shows_today_button)
}

fn draw_day_header<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, selected: Date) {
    let label = format!("{} {}", weekday_name(selected), selected.day);
    let baseline = WEEK_BOTTOM + 8 + 16 + text::ascent(FontId::DayHeader);
    let _ = text::draw_text(
        fb,
        FontId::DayHeader,
        Point::new(CX, baseline),
        Align::Center,
        Gray4::BLACK,
        &label,
    );
}

fn draw_payment<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, payment: &Payment) -> i32 {
    let mut y = PAYMENT_TOP;
    y = draw_centred_line(fb, FontId::CardSub, y, Gray4::BLACK, "Do zapłaty");
    for line in wrap(
        FontId::PayName,
        &payment.title,
        u32::try_from(COL_W).unwrap_or(0),
        2,
    ) {
        y = draw_centred_line(fb, FontId::PayName, y, Gray4::BLACK, &line);
    }
    let amount = format_amount(payment.amount_gr);
    let amount_font = fit_amount_font(&amount, u32::try_from(COL_W).unwrap_or(0));
    y = draw_centred_line(fb, amount_font, y, Gray4::BLACK, &amount);
    let due = format!("do {:02}.{:02}", payment.due.day, payment.due.month);
    draw_centred_line(fb, FontId::CardSubFull, y, Gray4::BLACK, &due)
}

fn draw_centred_line<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    top: i32,
    colour: Gray4,
    line: &str,
) -> i32 {
    let baseline = top + text::ascent(font);
    let _ = text::draw_text(
        fb,
        font,
        Point::new(CX, baseline),
        Align::Center,
        colour,
        line,
    );
    top + i32::try_from(text::line_height(font)).unwrap_or(0)
}

fn fit_amount_font(text: &str, max_w: u32) -> FontId {
    const TRY: [FontId; 3] = [FontId::CardAmount, FontId::PayAmount, FontId::Weekday];
    TRY.into_iter()
        .find(|&font| text::measure(font, text) <= max_w)
        .unwrap_or(FontId::Weekday)
}

fn draw_qr_block<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    payment: &Payment,
    text_bottom: i32,
    shows_today: bool,
) -> Option<Rect> {
    let matrix = payment_matrix(payment)?;
    let y0 = text_bottom + QR_GAP;
    let max_bottom = if shows_today {
        l::TODAY_BUTTON.y - QR_GAP
    } else {
        PANEL_BOTTOM
    };
    let max_side = i32::from(QR_BOX_TARGET).min(max_bottom - y0);
    if max_side < i32::from(QR_BOX_MIN) {
        return None;
    }
    let side = u16::try_from(max_side).unwrap_or(QR_BOX_MIN);
    let x0 = COL_X + (COL_W - i32::from(side)) / 2;
    draw_qr(fb, &matrix, x0, y0, side);
    Some(Rect::new(x0, y0, i32::from(side), i32::from(side)))
}

fn payment_matrix(payment: &Payment) -> Option<qr::QrMatrix> {
    if let Some(text) = payment.qr_payload.as_deref().filter(|s| !s.is_empty()) {
        return match qr::encode_payload(text) {
            Ok(m) => Some(m),
            Err(qr::EncodeError::TooLong) => {
                log::info!("qr: too long");
                None
            }
        };
    }
    payment.qr.clone()
}
