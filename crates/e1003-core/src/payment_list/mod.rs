#[cfg(test)]
mod tests;

use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{DataSource, Date, Payment};
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{self as l, Rect};
use crate::month_grid::nav_button;
use crate::overdue_label;
use crate::qr::draw_qr;
use crate::slot::format_due;
use crate::slot::payment::{amount_text, recipient_line};
use crate::slot::payment::{any_test, draw_buttons, status_icon};
use crate::test_tag;
use crate::text::{self, Align, FontId};

/// The right column state: the main view, the payment list, or the full QR card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Overlay {
    #[default]
    None,
    List {
        page: usize,
    },
    Card {
        index: usize,
    },
}

pub const AREA: Rect = Rect::new(l::RIGHT_X, 114, l::RIGHT_W, 1274);
pub const HEADER_H: i32 = 112;
pub const ROW_H: i32 = 132;
pub const ROWS: usize = 7;
pub const PAGER: Rect = Rect::new(l::RIGHT_X, 1268, l::RIGHT_W, 120);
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

pub const SKIP: Rect = Rect::new(AREA.x, AREA.y + AREA.h - 24 - BUTTON_H, SKIP_W, BUTTON_H);
pub const PAID: Rect = Rect::new(
    AREA.x + SKIP_W + BUTTON_GAP,
    SKIP.y,
    AREA.w - SKIP_W - BUTTON_GAP,
    BUTTON_H,
);

/// The listed payments: only open ones ([`Payment::is_open`], issue 217), overdue by due
/// date, then pending by due date. A paid, skipped or 0 PLN payment is not listed.
#[must_use]
pub fn ordered(payments: &[Payment], today: Date) -> Vec<&Payment> {
    let mut list: Vec<&Payment> = payments.iter().filter(|p| p.is_open()).collect();
    list.sort_by_key(|p| (!p.is_overdue(today), p.due_order()));
    list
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

/// The index (in [`ordered`]) of the row at the touch, on `page`.
#[must_use]
pub fn row_hit(payments: &[Payment], today: Date, page: usize, x: i32, y: i32) -> Option<usize> {
    let top = AREA.y + HEADER_H;
    let in_rows = Rect::new(AREA.x, top, AREA.w, ROW_H * 7).contains(x, y);
    let index = page * ROWS + usize::try_from((y - top) / ROW_H).ok()?;
    (in_rows && index < ordered(payments, today).len()).then_some(index)
}

fn clear(fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>) {
    let _ = fb.fill_solid(&AREA.rectangle(), Gray4::WHITE);
}

fn draw_header(fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>, test: bool) {
    nav_button(fb, BACK, Icon::Back);
    let card = Point::new(BACK.x + BACK.w + GAP, BACK.y + (BACK.h - 44) / 2);
    let _ = icons::draw(fb, Icon::Card, card, CARD_W, Style::NORMAL);
    let tag_x = card.x + i32::from(CARD_W) + GAP;
    test_tag::draw(fb, test_tag::tag_at(tag_x, BACK.centre().1), test);
    let line = Rect::new(AREA.x, AREA.y + HEADER_H - 4, AREA.w, 4);
    let _ = fb.fill_solid(&line.rectangle(), Gray4::BLACK);
}

fn draw_row(
    fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>,
    p: &Payment,
    top: i32,
    today: Date,
) {
    let cy = top + ROW_H / 2;
    let ink = Gray4::BLACK;
    let left = AREA.x + ROW_MARGIN;
    let half = i32::from(STATUS_ICON / 2);
    let at = Point::new(left, cy - half);
    let _ = icons::draw(fb, status_icon(p, today), at, STATUS_ICON, Style::NORMAL);
    let next = AREA.x + AREA.w - ROW_MARGIN - TARGET;
    let amount_right = next - GAP;
    let name_x = left + i32::from(STATUS_ICON) + GAP;
    let geom = crate::slot::payment::RowGeom {
        name_x,
        amount_right,
        fixed_due_x: amount_right - AMOUNT_W - DUE_W,
        gap: GAP,
    };
    let overdue = p.is_overdue(today);
    let layout = crate::slot::payment::row_layout(
        p,
        today,
        &geom,
        crate::overdue_label::reserve(overdue),
        ROW_H,
    );
    let put = |fb: &mut FrameBuffer<_>, font, x, y, align, colour, s: &str| {
        let at = Point::new(x, text::centre_baseline(font, y));
        text::draw_text(fb, font, at, align, colour, s);
    };
    match &layout {
        crate::slot::payment::RowLayout::OneLine(texts) => {
            let due_x = texts.due_x;
            let bar_room = overdue_label::draw_left_of(fb, due_x - GAP, cy, overdue);
            let room = u32::try_from(due_x - GAP - name_x - bar_room).unwrap_or(0);
            let name = text::fit_ellipsis(FontId::PayName, &p.title, room);
            put(fb, FontId::PayName, name_x, cy, Align::Left, ink, &name);
            put(
                fb,
                FontId::PayDue,
                due_x,
                cy,
                Align::Left,
                SECONDARY,
                &texts.due,
            );
            put(
                fb,
                texts.amount_font,
                amount_right,
                cy,
                Align::Right,
                ink,
                &texts.amount,
            );
        }
        crate::slot::payment::RowLayout::TwoLines {
            due,
            amount,
            amount_font,
        } => {
            let name_cy = top + ROW_H / 2 - 28;
            let detail_cy = top + ROW_H / 2 + 30;
            let bar_room = overdue_label::draw_left_of(fb, amount_right, name_cy, overdue);
            let room = u32::try_from(amount_right - bar_room - name_x).unwrap_or(0);
            let name = text::fit_ellipsis(FontId::PayName, &p.title, room);
            put(
                fb,
                FontId::PayName,
                name_x,
                name_cy,
                Align::Left,
                ink,
                &name,
            );
            put(
                fb,
                FontId::PayDue,
                name_x,
                detail_cy,
                Align::Left,
                SECONDARY,
                due,
            );
            put(
                fb,
                *amount_font,
                amount_right,
                detail_cy,
                Align::Right,
                ink,
                amount,
            );
        }
    }
    let at = Point::new(
        next + (TARGET - i32::from(NEXT_ICON)) / 2,
        cy - i32::from(NEXT_ICON) / 2,
    );
    let _ = icons::draw(fb, Icon::Next, at, NEXT_ICON, Style::NORMAL);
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
    draw_header(fb, any_test(payments));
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

const NO_QR_TEXT: &str = "Brak kodu QR";
const NO_QR_BORDER: i32 = 4;

/// The fallback of the QR card: a grey frame and a short text in the place of the code. It
/// has no black pixel, so nobody can take it for a code. It is used when the payment has no
/// QR, the QR is not valid, or the data is test data from a live source.
fn draw_no_qr(fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>) {
    let b = NO_QR_BORDER;
    let edges = [
        Rect::new(QR_BOX.x, QR_BOX.y, QR_BOX.w, b),
        Rect::new(QR_BOX.x, QR_BOX.y + QR_BOX.h - b, QR_BOX.w, b),
        Rect::new(QR_BOX.x, QR_BOX.y, b, QR_BOX.h),
        Rect::new(QR_BOX.x + QR_BOX.w - b, QR_BOX.y, b, QR_BOX.h),
    ];
    for edge in edges {
        let _ = fb.fill_solid(&edge.rectangle(), SEPARATOR);
    }
    let (cx, cy) = QR_BOX.centre();
    let at = Point::new(cx, text::centre_baseline(FontId::CardSubFull, cy));
    text::draw_text(
        fb,
        FontId::CardSubFull,
        at,
        Align::Center,
        SECONDARY,
        NO_QR_TEXT,
    );
}

/// Draws the full QR card (07c) of one payment: header, QR 540 px, the information column
/// and the two buttons. `hold_percent` is the progress of the "paid" hold. The QR comes from
/// [`Payment::qr_matrix`]: live test data has no QR. Without a QR the amount stays
/// the largest text of the card.
pub fn draw_full_card(
    fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>,
    p: &Payment,
    today: Date,
    hold_percent: u8,
    source: DataSource,
) {
    draw_full_card_with(fb, p, today, hold_percent, source, true);
}

/// The amount line of the full card. An unknown amount uses the title font, which has letters.
fn draw_full_amount(
    fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>,
    p: &Payment,
    top: i32,
) -> i32 {
    let font = if p.amount_unknown() {
        FontId::CardTitleFull
    } else {
        FontId::CardAmountFull
    };
    column_text(fb, font, top, Gray4::BLACK, &amount_text(p))
}

/// [`draw_full_card`]. `buttons` false hides the skip and paid buttons (live data).
pub fn draw_full_card_with(
    fb: &mut FrameBuffer<impl AsRef<[u8]> + AsMut<[u8]>>,
    p: &Payment,
    today: Date,
    hold_percent: u8,
    source: DataSource,
    buttons: bool,
) {
    clear(fb);
    draw_header(fb, p.test);
    match p.qr_matrix(source) {
        Some(qr) => draw_qr(fb, &qr, QR_BOX.x, QR_BOX.y, QR_SIDE),
        None => draw_no_qr(fb),
    }
    let top = QR_BOX.y - 40 + 60;
    let icon = status_icon(p, today);
    let _ = icons::draw(fb, icon, Point::new(COL_X, top), FULL_STATUS, Style::NORMAL);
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
        &format_due(p, today),
    );
    let date_right = at.x + i32::try_from(date_w).unwrap_or(0);
    overdue_label::draw_right_of(fb, date_right, cy, p.is_overdue(today));
    let next = top + i32::from(FULL_STATUS) + 12;
    let next = column_text(fb, FontId::CardTitleFull, next, Gray4::BLACK, &p.title);
    let next = draw_full_amount(fb, p, next);
    if let Some(recipient) = recipient_line(p) {
        column_text(fb, FontId::CardSubFull, next, SECONDARY, recipient);
    }
    if buttons {
        draw_buttons(fb, (SKIP, PAID), hold_percent);
    }
}
