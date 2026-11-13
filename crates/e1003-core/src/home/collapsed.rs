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
use crate::overdue_label;
use crate::qr::{self, draw_qr};
use crate::slot::{format_amount, wrap};
use crate::text::{self, Align, FontId};

/// Target QR square in px (mockup B).
pub const QR_BOX_TARGET: u16 = 520;
/// Smallest QR when space is reserved above the today button (35 mm).
pub const QR_BOX_MIN: u16 = 313;
const COL_X: i32 = l::GRID_X;
const COL_W: i32 = 7 * l::CELL_W;
const CX: i32 = COL_X + COL_W / 2;
const WEEK_BOTTOM: i32 = l::GRID_Y + l::CELL_H;
/// Space from the week row to the day-header block.
const HEADER_GAP: i32 = 8;
const HEADER_TOP: i32 = WEEK_BOTTOM + HEADER_GAP;
/// Extra pad above the day-header baseline inside the header block.
const HEADER_PAD: i32 = 8;
const PAYMENT_TOP: i32 = 568;
/// Gap under the payment copy. Tight so a two-line title still leaves a 520 px QR.
const QR_GAP: i32 = 12;
const PANEL_BOTTOM: i32 = 1404 - 28;
const AMOUNT_DUE_GAP: &str = "  ";
/// Space under the overdue bar.
const BAR_GAP: i32 = 8;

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
fn layout(text_bottom: i32, qr: Option<Rect>) -> CollapsedLayout {
    let header = Rect::new(COL_X, HEADER_TOP, COL_W, PAYMENT_TOP - HEADER_TOP);
    let payment = Rect::new(COL_X, PAYMENT_TOP, COL_W, text_bottom - PAYMENT_TOP);
    let week_row = Rect::new(l::GRID_X, l::GRID_Y, COL_W, l::CELL_H);
    CollapsedLayout {
        week_row,
        header,
        payment,
        qr,
    }
}

/// Paints the header, payment block and QR. Returns the layout metrics. An overdue payment
/// (see `today`) gets the "PO TERMINIE" bar under the "Do zapłaty" label.
///
/// When `reserve_today_button` is true, the QR stays above [`l::TODAY_BUTTON`]. The home
/// view always reserves that space because the under-grid button is always drawn.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    payment: &Payment,
    selected: Date,
    today: Date,
    reserve_today_button: bool,
) -> CollapsedLayout {
    draw_day_header(fb, selected);
    let text_bottom = draw_payment(fb, payment, payment.is_overdue(today));
    let qr = draw_qr_block(fb, payment, text_bottom, reserve_today_button);
    layout(text_bottom, qr)
}

fn draw_day_header<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, selected: Date) {
    let label = format!("{} {}", weekday_name(selected), selected.day);
    let baseline = HEADER_TOP + HEADER_PAD + text::ascent(FontId::DayHeader);
    let _ = text::draw_text(
        fb,
        FontId::DayHeader,
        Point::new(CX, baseline),
        Align::Center,
        Gray4::BLACK,
        &label,
    );
}

fn draw_payment<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    payment: &Payment,
    overdue: bool,
) -> i32 {
    let mut y = PAYMENT_TOP;
    y = draw_centred_line(fb, FontId::PayLabel, y, Gray4::BLACK, "Do zapłaty");
    y = draw_bar_row(fb, y, overdue);
    for line in wrap(
        FontId::PayName,
        &payment.title,
        u32::try_from(COL_W).unwrap_or(0),
        2,
    ) {
        y = draw_centred_line(fb, FontId::PayName, y, Gray4::BLACK, &line);
    }
    draw_amount_and_due(fb, y, payment)
}

/// The overdue bar, centred, at `top`. Returns the top of the next line.
fn draw_bar_row<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    top: i32,
    overdue: bool,
) -> i32 {
    let w = overdue_label::bar_w();
    let bar = overdue_label::bar_at(CX - w / 2, top + overdue_label::BAR_H / 2);
    if overdue_label::draw(fb, bar, overdue) {
        top + overdue_label::BAR_H + BAR_GAP
    } else {
        top
    }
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

fn draw_amount_and_due<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    top: i32,
    payment: &Payment,
) -> i32 {
    let amount = format_amount(payment.amount_gr);
    let due = format!("do {:02}.{:02}", payment.due.day, payment.due.month);
    let due_font = FontId::CardSubFull;
    let gap = text::measure(due_font, AMOUNT_DUE_GAP);
    let due_w = text::measure(due_font, &due);
    let col_w = u32::try_from(COL_W).unwrap_or(0);
    let amount_budget = col_w.saturating_sub(gap.saturating_add(due_w));
    let amount_font = fit_amount_font(&amount, amount_budget);
    let amount_w = text::measure(amount_font, &amount);
    let row_w = i32::try_from(amount_w.saturating_add(gap).saturating_add(due_w)).unwrap_or(0);
    let left = CX - row_w / 2;
    let baseline = top + text::ascent(amount_font).max(text::ascent(due_font));
    draw_left(fb, amount_font, left, baseline, &amount);
    let due_x = left + i32::try_from(amount_w.saturating_add(gap)).unwrap_or(0);
    draw_left(fb, due_font, due_x, baseline, &due);
    let line = text::line_height(amount_font).max(text::line_height(due_font));
    top + i32::try_from(line).unwrap_or(0)
}

fn draw_left<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    x: i32,
    baseline: i32,
    line: &str,
) {
    let _ = text::draw_text(
        fb,
        font,
        Point::new(x, baseline),
        Align::Left,
        Gray4::BLACK,
        line,
    );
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
    reserve_today_button: bool,
) -> Option<Rect> {
    let matrix = qr::matrix_for_payment_draw(payment.qr_payload.as_deref(), payment.qr.as_ref())?;
    let y0 = text_bottom + QR_GAP;
    let max_bottom = if reserve_today_button {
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
