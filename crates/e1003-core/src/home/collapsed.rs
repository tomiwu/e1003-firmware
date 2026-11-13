//! Left column of mockup B: day header, payment text and QR below the week row.

#[cfg(test)]
mod tests;

use alloc::format;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{DataSource, Date, Payment};
use crate::day_list::weekday_name;
use crate::framebuffer::FrameBuffer;
use crate::layout::{self as l, Rect};
use crate::overdue_label;
use crate::qr::{QrMatrix, draw_qr};
use crate::slot::{format_amount, format_due, wrap};
use crate::test_tag;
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
const DUE_FONT: FontId = FontId::CardSubFull;
/// Amount fonts when the due date is on the same row (card with a QR), largest first.
const BESIDE_DUE: [FontId; 3] = [FontId::CardAmount, FontId::PayAmount, FontId::Weekday];
/// Amount fonts of a card without a QR: the amount is the largest text (issue 217).
const AMOUNT_FIRST: [FontId; 4] = [
    FontId::CardAmountFull,
    FontId::CardAmount,
    FontId::PayAmount,
    FontId::Weekday,
];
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
    /// The TEST tag, when drawn (test data).
    pub tag: Option<Rect>,
    /// Font of the amount.
    pub amount_font: FontId,
}

/// Builds layout boxes from the last painted line and the QR choice.
#[must_use]
fn layout(
    (text_bottom, amount_font): (i32, FontId),
    qr: Option<Rect>,
    tag: Option<Rect>,
) -> CollapsedLayout {
    let header = Rect::new(COL_X, HEADER_TOP, COL_W, PAYMENT_TOP - HEADER_TOP);
    let payment = Rect::new(COL_X, PAYMENT_TOP, COL_W, text_bottom - PAYMENT_TOP);
    let week_row = Rect::new(l::GRID_X, l::GRID_Y, COL_W, l::CELL_H);
    CollapsedLayout {
        week_row,
        header,
        payment,
        qr,
        tag,
        amount_font,
    }
}

/// Paints the header, payment block and QR. Returns the layout metrics. An overdue payment
/// (see `today`) gets the "PO TERMINIE" bar under the "Do zapłaty" label. Test data gets the
/// TEST tag at the right of that label.
///
/// When `reserve_today_button` is true, the QR stays above [`l::TODAY_BUTTON`]. The home
/// view always reserves that space because the under-grid button is always drawn. The QR
/// comes from [`Payment::qr_matrix`] (live test data has no QR). Without a QR the amount
/// is the largest text, on its own line.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    payment: &Payment,
    selected: Date,
    today: Date,
    reserve_today_button: bool,
    source: DataSource,
) -> CollapsedLayout {
    let matrix = payment.qr_matrix(source);
    draw_day_header(fb, selected);
    let tag = test_tag::draw(fb, tag_rect(), payment.test);
    let text = draw_payment(fb, payment, today, matrix.is_some());
    let qr = matrix.and_then(|m| draw_qr_block(fb, &m, text.0, reserve_today_button));
    layout(text, qr, tag)
}

/// The TEST tag: right end of the column, on the "Do zapłaty" line.
fn tag_rect() -> Rect {
    let half = i32::try_from(text::line_height(FontId::PayLabel) / 2).unwrap_or(0);
    test_tag::tag_to_right(COL_X + COL_W, PAYMENT_TOP + half)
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

/// The payment copy. Returns the bottom of the last line and the amount font.
fn draw_payment<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    payment: &Payment,
    today: Date,
    has_qr: bool,
) -> (i32, FontId) {
    let mut y = PAYMENT_TOP;
    y = draw_centred_line(fb, FontId::PayLabel, y, Gray4::BLACK, "Do zapłaty");
    y = draw_bar_row(fb, y, payment.is_overdue(today));
    for line in wrap(
        FontId::PayName,
        &payment.title,
        u32::try_from(COL_W).unwrap_or(0),
        2,
    ) {
        y = draw_centred_line(fb, FontId::PayName, y, Gray4::BLACK, &line);
    }
    let amount = format_amount(payment.amount_gr);
    let due = format!("termin: {}", format_due(payment.due, today));
    if has_qr {
        draw_amount_and_due(fb, y, &amount, &due)
    } else {
        draw_amount_first(fb, y, &amount, &due)
    }
}

/// Card without a QR: the amount in the largest font that fits, then the due date below.
fn draw_amount_first<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    top: i32,
    amount: &str,
    due: &str,
) -> (i32, FontId) {
    let font = fit_amount_font(&AMOUNT_FIRST, amount, u32::try_from(COL_W).unwrap_or(0));
    let y = draw_centred_line(fb, font, top, Gray4::BLACK, amount);
    (draw_centred_line(fb, DUE_FONT, y, Gray4::BLACK, due), font)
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

/// Card with a QR: the amount and the due date on one row.
fn draw_amount_and_due<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    top: i32,
    amount: &str,
    due: &str,
) -> (i32, FontId) {
    let due_font = DUE_FONT;
    let gap = text::measure(due_font, AMOUNT_DUE_GAP);
    let due_w = text::measure(due_font, due);
    let col_w = u32::try_from(COL_W).unwrap_or(0);
    let amount_budget = col_w.saturating_sub(gap.saturating_add(due_w));
    let amount_font = fit_amount_font(&BESIDE_DUE, amount, amount_budget);
    let amount_w = text::measure(amount_font, amount);
    let row_w = i32::try_from(amount_w.saturating_add(gap).saturating_add(due_w)).unwrap_or(0);
    let left = CX - row_w / 2;
    let baseline = top + text::ascent(amount_font).max(text::ascent(due_font));
    draw_left(fb, amount_font, left, baseline, amount);
    let due_x = left + i32::try_from(amount_w.saturating_add(gap)).unwrap_or(0);
    draw_left(fb, due_font, due_x, baseline, due);
    let line = text::line_height(amount_font).max(text::line_height(due_font));
    (top + i32::try_from(line).unwrap_or(0), amount_font)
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

/// The first of `fonts` in which `text` fits `max_w`, else the smallest.
fn fit_amount_font(fonts: &[FontId], text: &str, max_w: u32) -> FontId {
    fonts
        .iter()
        .copied()
        .find(|&font| text::measure(font, text) <= max_w)
        .unwrap_or(FontId::Weekday)
}

fn draw_qr_block<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    matrix: &QrMatrix,
    text_bottom: i32,
    reserve_today_button: bool,
) -> Option<Rect> {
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
    draw_qr(fb, matrix, x0, y0, side);
    Some(Rect::new(x0, y0, i32::from(side), i32::from(side)))
}
