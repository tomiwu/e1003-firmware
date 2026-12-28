use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::{PREVIEW_DAYS, add_days};
use crate::contract::{DataSource, Date, Payment};
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{MARGIN, Rect};
use crate::overdue_label;
use crate::qr::draw_qr;
use crate::test_tag;
use crate::text::{self, Align, FontId};

const QR_SIDE: i32 = 360;
const COLUMN_GAP: i32 = 28;
const BUTTON_H: i32 = 96;
const SKIP_W: i32 = 210;
const BUTTON_GAP: i32 = 20;
const BUTTON_RADIUS: u16 = 12;
const SKIP_ICON: u16 = 60;
const HOLD_ICON: u16 = 84;
const STATUS_ICON: u16 = 48;
const SECONDARY: Gray4 = Gray4::new(5);
const SEPARATOR: Gray4 = Gray4::new(10);
const HEADER_H: i32 = 72;
const ROW_H: i32 = 104;
const MAX_ROWS: usize = 2;
const NEXT_TARGET: i32 = 88;
const NEXT_ICON: u16 = 44;
const CARD_W: u16 = 64;
const AMOUNT_W: i32 = 250;
const DUE_W: i32 = 150;

fn qr_rect(area: Rect) -> Rect {
    let side = QR_SIDE.min(area.h - 32).min(area.w / 2);
    Rect::new(area.x + MARGIN, area.y + 16, side, side)
}

fn col_x(qr: Rect) -> i32 {
    qr.x + qr.w + COLUMN_GAP
}

fn col_w(area: Rect, qr: Rect) -> i32 {
    area.x + area.w - MARGIN - col_x(qr)
}

/// QR square for hit tests.
pub(super) fn qr_box(area: Rect) -> Rect {
    qr_rect(area)
}

/// The "skip" and "paid" button rectangles for the QR card.
pub(crate) fn buttons(area: Rect) -> (Rect, Rect) {
    let qr = qr_rect(area);
    let col = col_x(qr);
    let button_y = qr.y + qr.h - BUTTON_H;
    let col_width = col_w(area, qr);
    let skip = Rect::new(col, button_y, SKIP_W, BUTTON_H);
    let paid = Rect::new(
        col + SKIP_W + BUTTON_GAP,
        button_y,
        col_width - SKIP_W - BUTTON_GAP,
        BUTTON_H,
    );
    (skip, paid)
}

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

/// The text of an unknown amount.
pub const UNKNOWN_AMOUNT: &str = "Kwota nieznana";

/// The amount text of a payment: the formatted amount, or [`UNKNOWN_AMOUNT`].
#[must_use]
pub fn amount_text(p: &Payment) -> String {
    p.amount_gr
        .map_or_else(|| String::from(UNKNOWN_AMOUNT), format_amount)
}

/// The font of an amount text. An unknown amount uses `letters`, a font with letters.
#[must_use]
pub fn amount_font(p: &Payment, digits: FontId, letters: FontId) -> FontId {
    if p.amount_unknown() { letters } else { digits }
}

/// The left edge of the due text in a row. `fixed` is used when the due text and the amount
/// text do not overlap. Otherwise the due text moves left, so that it ends `gap` before the
/// amount text.
#[must_use]
pub fn due_start(
    amount_right: i32,
    fixed: i32,
    due: &str,
    amount_font: FontId,
    amount: &str,
    gap: i32,
) -> i32 {
    let due_w = i32::try_from(text::measure(FontId::PayDue, due)).unwrap_or(0);
    let amount_w = i32::try_from(text::measure(amount_font, amount)).unwrap_or(0);
    fixed.min(amount_right - amount_w - gap - due_w)
}

/// The recipient line of a card. `None` when the recipient is the same text as the title,
/// so that the card does not show the same text twice.
#[must_use]
pub fn recipient_line(p: &Payment) -> Option<&str> {
    (p.recipient.trim() != p.title.trim()).then_some(p.recipient.as_str())
}

const MONTHS: [&str; 12] = [
    "sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru",
];

/// The due date in words (issue 217): `dziś` for `today`, `jutro` for the next day, else a
/// short date such as `10 lis`.
#[must_use]
pub fn format_due(p: &Payment, today: Date) -> String {
    let Some(due) = p.due else {
        return no_due_text(p.month);
    };
    if due == today {
        return String::from("dziś");
    }
    if due == add_days(today, 1) {
        return String::from("jutro");
    }
    let month = MONTHS
        .get(usize::from(due.month.wrapping_sub(1)))
        .copied()
        .unwrap_or("");
    alloc::format!("{} {month}", due.day)
}

/// Text for a payment without a due date: "Brak terminu", plus the billing month when known.
fn no_due_text(month: Option<crate::contract::Month>) -> String {
    match month {
        Some(m) => alloc::format!("Brak terminu {:02}.{}", m.month, m.year),
        None => String::from("Brak terminu"),
    }
}

/// The status icon of an open payment: overdue or pending.
pub(crate) fn status_icon(p: &Payment, today: Date) -> Icon {
    if p.is_overdue(today) {
        Icon::Overdue
    } else {
        Icon::Pending
    }
}

/// True when one of the payments is test data (the `test` flag of the block).
pub(crate) fn any_test(payments: &[Payment]) -> bool {
    payments.iter().any(|p| p.test)
}

/// Rows of the preview: open overdue payments, then the [`upcoming`] ones, earliest first. A
/// payment due today is not a row: the QR card shows it.
pub(super) fn preview_rows(payments: &[Payment], today: Date) -> Vec<&Payment> {
    let mut list = upcoming(payments, today);
    list.extend(
        payments
            .iter()
            .filter(|p| p.is_open() && p.is_overdue(today)),
    );
    list.sort_by_key(|p| p.due_order());
    list
}

/// Open payments due after `today` and within [`PREVIEW_DAYS`], earliest first.
pub(super) fn upcoming(payments: &[Payment], today: Date) -> Vec<&Payment> {
    let limit = add_days(today, PREVIEW_DAYS);
    let mut list: Vec<&Payment> = payments
        .iter()
        .filter(|p| p.is_open() && p.due.is_some_and(|due| due > today && due <= limit))
        .collect();
    list.sort_by_key(|p| p.due_order());
    list
}

/// The amount line of the slot card. An unknown amount uses the title font, which has letters.
fn draw_card_amount<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    p: &Payment,
    col: i32,
    room: i32,
    top: i32,
) -> i32 {
    let font = if p.amount_unknown() {
        FontId::CardTitle
    } else {
        FontId::CardAmount
    };
    text_at(fb, font, col, room, top, Gray4::BLACK, &amount_text(p))
}

fn text_at<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    col: i32,
    col_width: i32,
    top: i32,
    colour: Gray4,
    line: &str,
) -> i32 {
    let fitted = text::fit_ellipsis(font, line, u32::try_from(col_width).unwrap_or(0));
    let at = Point::new(col, top + text::ascent(font));
    text::draw_text(fb, font, at, Align::Left, colour, &fitted);
    top + i32::try_from(text::line_height(font)).unwrap_or(0)
}

/// The QR card: QR, status and date, title, amount (with the TEST tag for test data),
/// recipient, and the two buttons. `hold_percent` is the progress of the "paid" hold. Live
/// test data has no QR.
pub(super) fn draw_card<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Rect,
    p: &Payment,
    (today, source): (Date, DataSource),
    hold_percent: u8,
    show_buttons: bool,
) {
    let qr = qr_rect(area);
    if let Some(matrix) = p.qr_matrix(source) {
        let side = u16::try_from(qr.w).unwrap_or(0);
        draw_qr(fb, &matrix, qr.x, qr.y, side);
    }
    let col = col_x(qr);
    let width = col_w(area, qr);
    let top = qr.y;
    let half = i32::from(STATUS_ICON);
    let icon = status_icon(p, today);
    let _ = icons::draw(fb, icon, Point::new(col, top), STATUS_ICON, Style::NORMAL);
    let baseline = text::centre_baseline(FontId::CardDate, top + half / 2);
    let date_at = Point::new(col + half + 12, baseline);
    let date = format_due(p, today);
    let date_w = text::draw_text(
        fb,
        FontId::CardDate,
        date_at,
        Align::Left,
        Gray4::BLACK,
        &date,
    );
    let date_right = date_at.x + i32::try_from(date_w).unwrap_or(0);
    overdue_label::draw_right_of(fb, date_right, top + half / 2, p.is_overdue(today));
    let next = text_at(
        fb,
        FontId::CardTitle,
        col,
        width,
        top + half + 8,
        Gray4::BLACK,
        &p.title,
    );
    let amount_cy = next + i32::try_from(text::line_height(FontId::CardAmount) / 2).unwrap_or(0);
    let tag = test_tag::tag_to_right(col + width, amount_cy);
    let room = width - if p.test { tag.w + test_tag::GAP } else { 0 };
    test_tag::draw(fb, tag, p.test);
    let next = draw_card_amount(fb, p, col, room, next);
    if let Some(recipient) = recipient_line(p) {
        text_at(fb, FontId::CardSub, col, width, next, SECONDARY, recipient);
    }
    if show_buttons {
        draw_buttons(fb, buttons(area), hold_percent);
    }
}

/// The "skip" and "paid" buttons in the given rectangles.
pub(crate) fn draw_buttons<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    (skip, paid): (Rect, Rect),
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

/// The 7-day preview: card icon, count, ›, and up to two rows (overdue rows first).
pub(super) fn draw_preview<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Rect,
    payments: &[Payment],
    today: Date,
) {
    let list = preview_rows(payments, today);
    let head_cy = area.y + HEADER_H / 2;
    let x = area.x + MARGIN;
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
    let count_w = text::draw_text(
        fb,
        FontId::PayCount,
        count_at,
        Align::Left,
        Gray4::BLACK,
        &count,
    );
    let tag_x = count_at.x + i32::try_from(count_w).unwrap_or(0) + test_tag::GAP;
    test_tag::draw(fb, test_tag::tag_at(tag_x, head_cy), any_test(payments));
    let next_x = area.x + area.w - NEXT_TARGET / 2 - i32::from(NEXT_ICON / 2);
    let next_at = Point::new(next_x, head_cy - i32::from(NEXT_ICON / 2));
    let _ = icons::draw(fb, Icon::Next, next_at, NEXT_ICON, Style::NORMAL);
    for (row, p) in (0i32..).zip(list.iter().take(MAX_ROWS)) {
        draw_row(fb, area, p, area.y + HEADER_H + row * ROW_H, today);
    }
}

fn draw_row<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Rect,
    p: &Payment,
    top: i32,
    today: Date,
) {
    let cy = top + ROW_H / 2;
    let left = area.x + MARGIN;
    let right = area.x + area.w - MARGIN;
    let clock = i32::from(STATUS_ICON);
    let _ = icons::draw(
        fb,
        Icon::Pending,
        Point::new(left, cy - clock / 2),
        STATUS_ICON,
        Style::NORMAL,
    );
    let amount = amount_text(p);
    let amount_font = amount_font(p, FontId::PayAmount, FontId::CardSub);
    let due = format_due(p, today);
    let due_x = due_start(
        right,
        right - AMOUNT_W - DUE_W,
        &due,
        amount_font,
        &amount,
        20,
    );
    let name_x = left + clock + 20;
    let bar_room = overdue_label::draw_left_of(fb, due_x - 20, cy, p.is_overdue(today));
    let name_w = u32::try_from(due_x - name_x - 20 - bar_room).unwrap_or(0);
    let name = text::fit_ellipsis(FontId::PayName, &p.title, name_w);
    let at = Point::new(name_x, text::centre_baseline(FontId::PayName, cy));
    text::draw_text(fb, FontId::PayName, at, Align::Left, Gray4::BLACK, &name);
    let at = Point::new(due_x, text::centre_baseline(FontId::PayDue, cy));
    text::draw_text(fb, FontId::PayDue, at, Align::Left, SECONDARY, &due);
    let at = Point::new(right, text::centre_baseline(amount_font, cy));
    text::draw_text(fb, amount_font, at, Align::Right, Gray4::BLACK, &amount);
    let line = Rect::new(area.x + MARGIN, top + ROW_H - 2, area.w - 2 * MARGIN, 2);
    let _ = fb.fill_solid(&line.rectangle(), SEPARATOR);
}
