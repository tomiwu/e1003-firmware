//! The payment list (07) and the full QR card (07c) in the right column (UI spec v6.0,
//! sections 3.6 and 3.7). Both replace the day list, the pager and the slot.

#[cfg(test)]
mod tests;

use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{Date, PayStatus, Payment};
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{self as l, Rect};
use crate::month_grid::nav_button;
use crate::overdue_label;
use crate::qr::draw_qr;
use crate::slot::payment::draw_buttons;
use crate::slot::{format_amount, format_due};
use crate::text::{self, Align, FontId};

/// The right column state: the main view, the payment list, or the full QR card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Overlay {
    /// Day list and slot.
    #[default]
    None,
    /// The payment list on `page`.
    List {
        /// Page, from 0.
        page: usize,
    },
    /// The full QR card of the payment `index` in [`ordered`].
    Card {
        /// Index in the ordered list.
        index: usize,
    },
}

/// The area that the list or the card replaces.
pub const AREA: Rect = Rect::new(l::RIGHT_X, 114, l::RIGHT_W, 1274);
/// Header height; the 4 px line is its last part.
pub const HEADER_H: i32 = 112;
/// Row height.
pub const ROW_H: i32 = 132;
/// Rows on one page.
pub const ROWS: usize = 7;
/// Pager band: 120 px at the bottom.
pub const PAGER: Rect = Rect::new(l::RIGHT_X, 1268, l::RIGHT_W, 120);
/// Days back that a paid payment stays in the list.
pub const PAID_DAYS: i32 = 30;
/// The back button in the header.
pub const BACK: Rect = Rect::new(l::RIGHT_X, 114 + (HEADER_H - 88) / 2, 88, 88);

const SECONDARY: Gray4 = Gray4::new(5);
const SEPARATOR: Gray4 = Gray4::new(10);
const GAP: i32 = 28;
const ROW_MARGIN: i32 = 16;
const STATUS_ICON: u16 = 64;
const DUE_W: i32 = 150;
const AMOUNT_W: i32 = 250;
const TARGET: i32 = 88;
const NEXT_ICON: u16 = 44;
const CARD_W: u16 = 64;
const QR_SIDE: u16 = 540;
const QR_BOX: Rect = Rect::new(l::RIGHT_X, 114 + HEADER_H + 40, 540, 540);
const COL_GAP: i32 = 40;
const COL_X: i32 = QR_BOX.x + QR_BOX.w + COL_GAP;
const COL_W: i32 = l::RIGHT_X + l::RIGHT_W - COL_X;
const BUTTON_H: i32 = 120;
const SKIP_W: i32 = 300;
const BUTTON_GAP: i32 = 20;
const FULL_STATUS: u16 = 48;

/// The "skip" button of the full card: 24 px above the bottom of the area.
pub const SKIP: Rect = Rect::new(AREA.x, AREA.y + AREA.h - 24 - BUTTON_H, SKIP_W, BUTTON_H);
/// The "paid" button of the full card.
pub const PAID: Rect = Rect::new(
    AREA.x + SKIP_W + BUTTON_GAP,
    SKIP.y,
    AREA.w - SKIP_W - BUTTON_GAP,
    BUTTON_H,
);

/// Day count of the date since a fixed origin. Only differences matter.
fn day_number(d: Date) -> i32 {
    let y = i32::from(d.year) - i32::from(d.month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i32::from(d.month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i32::from(d.day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe
}

/// The listed payments: overdue by due date, pending by due date, then paid payments of the
/// last 30 days, newest first. A skipped payment is not listed.
#[must_use]
pub fn ordered(payments: &[Payment], today: Date) -> Vec<&Payment> {
    let mut list: Vec<&Payment> = payments.iter().filter(|p| listed(p, today)).collect();
    list.sort_by_key(|p| sort_key(p, today));
    list
}

fn listed(p: &Payment, today: Date) -> bool {
    match p.status {
        PayStatus::Pending => true,
        PayStatus::Paid => (0..=PAID_DAYS).contains(&(day_number(today) - day_number(p.due))),
        PayStatus::Skipped => false,
    }
}

fn sort_key(p: &Payment, today: Date) -> (u8, i32) {
    let day = day_number(p.due);
    match p.status {
        PayStatus::Pending if p.due < today => (0, day),
        PayStatus::Pending => (1, day),
        _ => (2, -day),
    }
}

/// Number of pages of the list (at least 1).
#[must_use]
pub fn pages(payments: &[Payment], today: Date) -> usize {
    ordered(payments, today).len().div_ceil(ROWS).max(1)
}

/// The page after a touch on the pager: the left half of the band goes back, the right half
/// forward. A hidden button (or a touch outside the band) gives `None`.
#[must_use]
pub fn pager_hit(page: usize, pages: usize, x: i32, y: i32) -> Option<usize> {
    if !PAGER.contains(x, y) {
        return None;
    }
    let left = x < PAGER.x + PAGER.w / 2;
    match (left, page > 0, page + 1 < pages) {
        (true, true, _) => Some(page - 1),
        (false, _, true) => Some(page + 1),
        _ => None,
    }
}

/// The index (in [`ordered`]) of the row at the touch, on `page`. Paid rows do not react.
#[must_use]
pub fn row_hit(payments: &[Payment], today: Date, page: usize, x: i32, y: i32) -> Option<usize> {
    let top = AREA.y + HEADER_H;
    let in_rows = Rect::new(AREA.x, top, AREA.w, ROW_H * 7).contains(x, y);
    let index = page * ROWS + usize::try_from((y - top) / ROW_H).ok()?;
    let list = ordered(payments, today);
    let row = list.get(index)?;
    (in_rows && row.status == PayStatus::Pending).then_some(index)
}

fn clear(fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>) {
    let _ = fb.fill_solid(&AREA.rectangle(), Gray4::WHITE);
}

fn draw_header(fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>) {
    nav_button(fb, BACK, Icon::Back);
    let card = Point::new(BACK.x + BACK.w + GAP, BACK.y + (BACK.h - 44) / 2);
    let _ = icons::draw(fb, Icon::Card, card, CARD_W, Style::NORMAL);
    let line = Rect::new(AREA.x, AREA.y + HEADER_H - 4, AREA.w, 4);
    let _ = fb.fill_solid(&line.rectangle(), Gray4::BLACK);
}

fn status_icon(p: &Payment, today: Date) -> (Icon, Gray4) {
    match p.status {
        PayStatus::Paid => (Icon::Paid, SECONDARY),
        _ if p.is_overdue(today) => (Icon::Overdue, Gray4::BLACK),
        _ => (Icon::Pending, Gray4::BLACK),
    }
}

fn draw_row(
    fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>,
    p: &Payment,
    top: i32,
    today: Date,
) {
    let cy = top + ROW_H / 2;
    let (icon, ink) = status_icon(p, today);
    let style = Style {
        ink,
        ..Style::NORMAL
    };
    let left = AREA.x + ROW_MARGIN;
    let half = i32::from(STATUS_ICON / 2);
    let _ = icons::draw(fb, icon, Point::new(left, cy - half), STATUS_ICON, style);
    let next = AREA.x + AREA.w - ROW_MARGIN - TARGET;
    let amount_right = next - GAP;
    let due_x = amount_right - AMOUNT_W - DUE_W;
    let name_x = left + i32::from(STATUS_ICON) + GAP;
    let overdue = p.is_overdue(today);
    overdue_label::draw(fb, overdue_label::bar_to_right(due_x - GAP, cy), overdue);
    let room = u32::try_from(due_x - GAP - name_x - overdue_label::reserve(overdue)).unwrap_or(0);
    let name = text::fit_ellipsis(FontId::PayName, &p.title, room);
    let put = |fb: &mut FrameBuffer<_>, font, x, align, colour, s: &str| {
        let at = Point::new(x, text::centre_baseline(font, cy));
        text::draw_text(fb, font, at, align, colour, s);
    };
    put(fb, FontId::PayName, name_x, Align::Left, ink, &name);
    put(
        fb,
        FontId::PayDue,
        due_x,
        Align::Left,
        SECONDARY,
        &format_due(p.due),
    );
    let amount = format_amount(p.amount_gr);
    put(
        fb,
        FontId::PayAmount,
        amount_right,
        Align::Right,
        ink,
        &amount,
    );
    if p.status != PayStatus::Paid {
        let at = Point::new(
            next + (TARGET - i32::from(NEXT_ICON)) / 2,
            cy - i32::from(NEXT_ICON) / 2,
        );
        let _ = icons::draw(fb, Icon::Next, at, NEXT_ICON, Style::NORMAL);
    }
    let line = Rect::new(AREA.x, top + ROW_H - 2, AREA.w, 2);
    let _ = fb.fill_solid(&line.rectangle(), SEPARATOR);
}

fn draw_pager(fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>, page: usize, count: usize) {
    let _ = fb.fill_solid(
        &Rect::new(PAGER.x, PAGER.y, PAGER.w, 4).rectangle(),
        Gray4::BLACK,
    );
    let y = PAGER.y + (PAGER.h - TARGET) / 2;
    if page > 0 {
        nav_button(
            fb,
            Rect::new(PAGER.x + l::MARGIN, y, TARGET, TARGET),
            Icon::Prev,
        );
    }
    if page + 1 < count {
        let x = PAGER.x + PAGER.w - l::MARGIN - TARGET;
        nav_button(fb, Rect::new(x, y, TARGET, TARGET), Icon::Next);
    }
    let (cx, cy) = PAGER.centre();
    let n = i32::try_from(count).unwrap_or(0);
    let d = i32::from(l::DOT_D);
    for i in 0..n {
        let current = usize::try_from(i).is_ok_and(|i| i == page);
        let at = Point::new(
            cx - (n - 1) * l::DOT_STEP / 2 + i * l::DOT_STEP - d / 2,
            cy - d / 2,
        );
        let _ = icons::draw(fb, Icon::PageDot { current }, at, l::DOT_D, Style::NORMAL);
    }
}

/// Draws the list (07): header, up to 7 rows of `page`, and the pager. A page after the last
/// shows the last page.
pub fn draw_list(
    fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>,
    payments: &[Payment],
    today: Date,
    page: usize,
) {
    clear(fb);
    draw_header(fb);
    let count = pages(payments, today);
    let page = page.min(count - 1);
    let list = ordered(payments, today);
    for (row, p) in (0i32..).zip(list.iter().skip(page * ROWS).take(ROWS)) {
        draw_row(fb, p, AREA.y + HEADER_H + row * ROW_H, today);
    }
    draw_pager(fb, page, count);
}

fn column_text(
    fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>,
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

/// Draws the full QR card (07c) of one payment: header, QR 540 px, the information column
/// and the two buttons. `hold_percent` is the progress of the "paid" hold.
pub fn draw_full_card(
    fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>,
    p: &Payment,
    today: Date,
    hold_percent: u8,
) {
    clear(fb);
    draw_header(fb);
    if let Some(qr) = &p.qr {
        draw_qr(fb, qr, QR_BOX.x, QR_BOX.y, QR_SIDE);
    }
    let (icon, ink) = status_icon(p, today);
    let style = Style {
        ink,
        ..Style::NORMAL
    };
    let top = QR_BOX.y - 40 + 60;
    let _ = icons::draw(fb, icon, Point::new(COL_X, top), FULL_STATUS, style);
    let cy = top + i32::from(FULL_STATUS) / 2;
    let at = Point::new(
        COL_X + i32::from(FULL_STATUS) + 12,
        text::centre_baseline(FontId::CardDate, cy),
    );
    let date_w = text::draw_text(
        fb,
        FontId::CardDate,
        at,
        Align::Left,
        Gray4::BLACK,
        &format_due(p.due),
    );
    let bar_x = at.x + i32::try_from(date_w).unwrap_or(0) + overdue_label::GAP;
    overdue_label::draw(fb, overdue_label::bar_at(bar_x, cy), p.is_overdue(today));
    let next = top + i32::from(FULL_STATUS) + 12;
    let next = column_text(fb, FontId::CardTitleFull, next, Gray4::BLACK, &p.title);
    let amount = format_amount(p.amount_gr);
    let next = column_text(fb, FontId::CardAmountFull, next, Gray4::BLACK, &amount);
    column_text(fb, FontId::CardSubFull, next, SECONDARY, &p.recipient);
    draw_buttons(fb, (SKIP, PAID), hold_percent);
}
