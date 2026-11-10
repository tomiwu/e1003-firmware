//! Payment views of the slot (UI spec v6.0, section 3.5): the QR card and the 7-day preview.

use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::{PREVIEW_DAYS, SLOT, add_days};
use crate::contract::{Date, PayStatus, Payment};
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{MARGIN, Rect};
use crate::qr::draw_qr;
use crate::text::{self, Align, FontId};

/// QR square: 360 px at (slot x + 24, slot y + 16).
pub(super) const QR_BOX: Rect = Rect::new(SLOT.x + MARGIN, SLOT.y + 16, 360, 360);
/// Side of the QR square in px.
const QR_SIDE: u16 = 360;
/// Gap between the QR and the information column.
const COLUMN_GAP: i32 = 28;
/// Left edge and width of the information column.
const COL_X: i32 = QR_BOX.x + QR_BOX.w + COLUMN_GAP;
const COL_W: i32 = SLOT.x + SLOT.w - MARGIN - COL_X;
/// Button row: 96 px high, at the bottom of the QR square.
const BUTTON_H: i32 = 96;
const BUTTON_Y: i32 = QR_BOX.y + QR_BOX.h - BUTTON_H;
const SKIP_W: i32 = 210;
const BUTTON_GAP: i32 = 20;
const BUTTON_RADIUS: u16 = 12;
const SKIP_ICON: u16 = 60;
const HOLD_ICON: u16 = 84;
/// Status icon next to the date.
const STATUS_ICON: u16 = 48;
/// Grey of secondary text (85) and of separators (170).
const SECONDARY: Gray4 = Gray4::new(5);
const SEPARATOR: Gray4 = Gray4::new(10);
/// Preview: header 72 px, rows 104 px (at most 2), separator 2 px.
const HEADER_H: i32 = 72;
const ROW_H: i32 = 104;
const MAX_ROWS: usize = 2;
const NEXT_TARGET: i32 = 88;
const NEXT_ICON: u16 = 44;
const CARD_W: u16 = 64;
const AMOUNT_W: i32 = 250;
const DUE_W: i32 = 150;

/// The "skip" button.
pub(crate) const SKIP: Rect = Rect::new(COL_X, BUTTON_Y, SKIP_W, BUTTON_H);
/// The "paid" hold button: the rest of the row.
pub(crate) const PAID: Rect = Rect::new(
    COL_X + SKIP_W + BUTTON_GAP,
    BUTTON_Y,
    COL_W - SKIP_W - BUTTON_GAP,
    BUTTON_H,
);

/// `1234,50 zł` as "1 234,50 zł".
#[must_use]
pub fn format_amount(amount_gr: u64) -> String {
    let (zl, gr) = (amount_gr / 100, amount_gr % 100);
    let digits = alloc::format!("{zl}");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    alloc::format!("{out},{gr:02} zł")
}

/// `10.03.` for the 10th of March.
#[must_use]
pub fn format_due(due: Date) -> String {
    alloc::format!("{:02}.{:02}.", due.day, due.month)
}

/// Pending payments due after `today` and within [`PREVIEW_DAYS`], earliest first.
pub(super) fn upcoming(payments: &[Payment], today: Date) -> Vec<&Payment> {
    let limit = add_days(today, PREVIEW_DAYS);
    let mut list: Vec<&Payment> = payments
        .iter()
        .filter(|p| p.status == PayStatus::Pending && p.due > today && p.due <= limit)
        .collect();
    list.sort_by_key(|p| p.due);
    list
}

fn text_at<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    top: i32,
    colour: Gray4,
    line: &str,
) -> i32 {
    let fitted = text::fit_ellipsis(font, line, u32::try_from(COL_W).unwrap_or(0));
    let at = Point::new(COL_X, top + text::ascent(font));
    text::draw_text(fb, font, at, Align::Left, colour, &fitted);
    top + i32::try_from(text::line_height(font)).unwrap_or(0)
}

/// The QR card: QR, status and date, title, amount, recipient, and the two buttons.
/// `hold_percent` is the progress of the "paid" hold.
pub(super) fn draw_card<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    p: &Payment,
    today: Date,
    hold_percent: u8,
) {
    if let Some(qr) = &p.qr {
        draw_qr(fb, qr, QR_BOX.x, QR_BOX.y, QR_SIDE);
    }
    let icon = if p.is_overdue(today) {
        Icon::Overdue
    } else {
        Icon::Pending
    };
    let top = QR_BOX.y;
    let half = i32::from(STATUS_ICON);
    let _ = icons::draw(fb, icon, Point::new(COL_X, top), STATUS_ICON, Style::NORMAL);
    let baseline = text::centre_baseline(FontId::CardDate, top + half / 2);
    let date_at = Point::new(COL_X + half + 12, baseline);
    let date = format_due(p.due);
    text::draw_text(
        fb,
        FontId::CardDate,
        date_at,
        Align::Left,
        Gray4::BLACK,
        &date,
    );
    let next = text_at(
        fb,
        FontId::CardTitle,
        top + half + 8,
        Gray4::BLACK,
        &p.title,
    );
    let amount = format_amount(p.amount_gr);
    let next = text_at(fb, FontId::CardAmount, next, Gray4::BLACK, &amount);
    text_at(fb, FontId::CardSub, next, SECONDARY, &p.recipient);
    draw_buttons(fb, SKIP, PAID, hold_percent);
}

/// The "skip" and "paid" buttons in the given rectangles.
pub(crate) fn draw_buttons<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    skip: Rect,
    paid: Rect,
    hold_percent: u8,
) {
    let _ = icons::button(
        fb,
        skip.rectangle(),
        BUTTON_RADIUS,
        4,
        Gray4::WHITE,
        Gray4::BLACK,
    );
    let (cx, cy) = skip.centre();
    let half = i32::from(SKIP_ICON / 2);
    let _ = icons::draw(
        fb,
        Icon::Skip,
        Point::new(cx - half, cy - half),
        SKIP_ICON,
        Style::NORMAL,
    );
    let _ = icons::button(
        fb,
        paid.rectangle(),
        BUTTON_RADIUS,
        0,
        Gray4::BLACK,
        Gray4::BLACK,
    );
    let (_, cy) = paid.centre();
    let ring = Point::new(paid.x + 12, cy - i32::from(HOLD_ICON / 2));
    let hold = Icon::HoldRing {
        percent: hold_percent.min(100),
    };
    let _ = icons::draw(fb, hold, ring, HOLD_ICON, Style::INVERTED);
    let label_x = paid.x + 12 + i32::from(HOLD_ICON) + (paid.w - 12 - i32::from(HOLD_ICON)) / 2;
    let baseline = text::centre_baseline(FontId::ButtonPaid, cy);
    let at = Point::new(label_x, baseline);
    text::draw_text(
        fb,
        FontId::ButtonPaid,
        at,
        Align::Center,
        Gray4::WHITE,
        "Zapłacone",
    );
}

/// The 7-day preview: card icon, count, ›, and up to two rows.
pub(super) fn draw_preview<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    payments: &[Payment],
    today: Date,
) {
    let list = upcoming(payments, today);
    let head_cy = SLOT.y + HEADER_H / 2;
    let x = SLOT.x + MARGIN;
    let _ = icons::draw(
        fb,
        Icon::Card,
        Point::new(x, head_cy - 22),
        CARD_W,
        Style::NORMAL,
    );
    let count_at = Point::new(
        x + i32::from(CARD_W) + 20,
        text::centre_baseline(FontId::PayCount, head_cy),
    );
    let count = alloc::format!("{}", list.len());
    text::draw_text(
        fb,
        FontId::PayCount,
        count_at,
        Align::Left,
        Gray4::BLACK,
        &count,
    );
    let next_x = SLOT.x + SLOT.w - NEXT_TARGET / 2 - i32::from(NEXT_ICON / 2);
    let next_at = Point::new(next_x, head_cy - i32::from(NEXT_ICON / 2));
    let _ = icons::draw(fb, Icon::Next, next_at, NEXT_ICON, Style::NORMAL);
    for (row, p) in (0i32..).zip(list.iter().take(MAX_ROWS)) {
        draw_row(fb, p, SLOT.y + HEADER_H + row * ROW_H);
    }
}

fn draw_row<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, p: &Payment, top: i32) {
    let cy = top + ROW_H / 2;
    let left = SLOT.x + MARGIN;
    let right = SLOT.x + SLOT.w - MARGIN;
    let clock = i32::from(STATUS_ICON);
    let _ = icons::draw(
        fb,
        Icon::Pending,
        Point::new(left, cy - clock / 2),
        STATUS_ICON,
        Style::NORMAL,
    );
    let due_x = right - AMOUNT_W - DUE_W;
    let name_x = left + clock + 20;
    let name_w = u32::try_from(due_x - name_x - 20).unwrap_or(0);
    let name = text::fit_ellipsis(FontId::PayName, &p.title, name_w);
    let at = Point::new(name_x, text::centre_baseline(FontId::PayName, cy));
    text::draw_text(fb, FontId::PayName, at, Align::Left, Gray4::BLACK, &name);
    let at = Point::new(due_x, text::centre_baseline(FontId::PayDue, cy));
    text::draw_text(
        fb,
        FontId::PayDue,
        at,
        Align::Left,
        SECONDARY,
        &format_due(p.due),
    );
    let at = Point::new(right, text::centre_baseline(FontId::PayAmount, cy));
    let amount = format_amount(p.amount_gr);
    text::draw_text(
        fb,
        FontId::PayAmount,
        at,
        Align::Right,
        Gray4::BLACK,
        &amount,
    );
    let line = Rect::new(SLOT.x + MARGIN, top + ROW_H - 2, SLOT.w - 2 * MARGIN, 2);
    let _ = fb.fill_solid(&line.rectangle(), SEPARATOR);
}
