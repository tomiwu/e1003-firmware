//! Quote, bio and fallback views of the slot (UI spec v6.0, section 3.5).

use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::SLOT;
use crate::contract::{Date, Quote};
use crate::day_list::weekday_name;
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{MARGIN, Rect};
use crate::text::{self, Align, FontId};

/// Grey of secondary text (author).
const SECONDARY: Gray4 = Gray4::new(5);
/// Left edge of the text.
const TEXT_X: i32 = SLOT.x + MARGIN;
/// Text width.
const TEXT_W: i32 = SLOT.w - 2 * MARGIN;
/// Baseline of the opening mark: its ink starts near y 916 (the ink of `„` starts about
/// 0.15 em above the baseline).
const MARK_BASELINE: i32 = 934;
/// Top of the first quote line.
const QUOTE_TOP: i32 = 950;
/// Quote line step (interlinia 70) and line count.
const QUOTE_STEP: i32 = 70;
const QUOTE_LINES: usize = 3;
/// Author row: 64 px, 24 px above the slot bottom.
const AUTHOR_ROW: Rect = Rect::new(SLOT.x, SLOT.y + SLOT.h - MARGIN - 64, SLOT.w, 64);
/// ⓘ size and the size of the touch targets.
const INFO: u16 = 64;
const TARGET: i32 = 88;
/// Bio header height, body step and line count.
const BIO_HEADER: i32 = 88;
const BIO_STEP: i32 = 57;
const BIO_LINES: usize = 6;
/// ✕ size.
const CLOSE: u16 = 52;

/// Touch target of the author row (whole row, at least 88 high).
pub(super) fn author_row() -> Rect {
    let (_, cy) = AUTHOR_ROW.centre();
    Rect::new(SLOT.x, cy - TARGET / 2, SLOT.w, TARGET)
}

/// Touch target of ✕ in the bio header.
pub(super) fn close_target() -> Rect {
    Rect::new(SLOT.x + SLOT.w - TARGET, SLOT.y, TARGET, TARGET)
}

/// Splits `text` into at most `max_lines` lines of at most `max_w` px, at spaces. When the
/// text does not fit, the last line ends with `…`. A word wider than a line is cut with `…`.
#[must_use]
pub fn wrap(font: FontId, text: &str, max_w: u32, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut words = text.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let candidate = if line.is_empty() {
            String::from(word)
        } else {
            alloc::format!("{line} {word}")
        };
        if text::measure(font, &candidate) <= max_w {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(core::mem::take(&mut line));
        }
        if lines.len() == max_lines {
            return finish(font, lines, max_w);
        }
        line = text::fit_ellipsis(font, word, max_w);
        if words.peek().is_none() {
            break;
        }
    }
    if !line.is_empty() {
        if lines.len() == max_lines {
            return finish(font, lines, max_w);
        }
        lines.push(line);
    }
    lines
}

/// Marks the last line as cut.
fn finish(font: FontId, mut lines: Vec<String>, max_w: u32) -> Vec<String> {
    if let Some(last) = lines.last_mut() {
        let cut = alloc::format!("{last}…");
        *last = if text::measure(font, &cut) <= max_w {
            cut
        } else {
            text::fit_ellipsis(font, &cut, max_w)
        };
    }
    lines
}

fn text_w() -> u32 {
    u32::try_from(TEXT_W).unwrap_or(0)
}

pub(super) fn draw_quote<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, q: &Quote) {
    text::draw_text(
        fb,
        FontId::QuoteMark,
        Point::new(TEXT_X, MARK_BASELINE),
        Align::Left,
        Gray4::BLACK,
        "„",
    );
    let first = QUOTE_TOP + text::ascent(FontId::Quote);
    for (row, line) in (0i32..).zip(wrap(FontId::Quote, &q.text, text_w(), QUOTE_LINES)) {
        let at = Point::new(TEXT_X, first + row * QUOTE_STEP);
        text::draw_text(fb, FontId::Quote, at, Align::Left, Gray4::BLACK, &line);
    }
    let (_, cy) = AUTHOR_ROW.centre();
    let info_w = if q.bio.is_some() { TARGET } else { 0 };
    let author_w = u32::try_from(TEXT_W - info_w).unwrap_or(0);
    let author = text::fit_ellipsis(FontId::Author, &alloc::format!("— {}", q.author), author_w);
    let baseline = text::centre_baseline(FontId::Author, cy);
    text::draw_text(
        fb,
        FontId::Author,
        Point::new(TEXT_X, baseline),
        Align::Left,
        SECONDARY,
        &author,
    );
    if q.bio.is_some() {
        let cx = SLOT.x + SLOT.w - MARGIN - 44;
        let half = i32::from(INFO / 2);
        let _ = icons::draw(
            fb,
            Icon::Info,
            Point::new(cx - half, cy - half),
            INFO,
            Style::NORMAL,
        );
    }
}

pub(super) fn draw_bio<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, q: &Quote) {
    let header_cy = SLOT.y + BIO_HEADER / 2;
    let title_w = u32::try_from(TEXT_W - TARGET).unwrap_or(0);
    let title = text::fit_ellipsis(FontId::BioTitle, &q.author, title_w);
    let baseline = text::centre_baseline(FontId::BioTitle, header_cy);
    text::draw_text(
        fb,
        FontId::BioTitle,
        Point::new(TEXT_X, baseline),
        Align::Left,
        Gray4::BLACK,
        &title,
    );
    let (cx, cy) = close_target().centre();
    let half = i32::from(CLOSE / 2);
    let _ = icons::draw(
        fb,
        Icon::Close,
        Point::new(cx - half, cy - half),
        CLOSE,
        Style::NORMAL,
    );
    let body = q.bio.as_deref().unwrap_or("");
    let first = SLOT.y + BIO_HEADER + text::ascent(FontId::BioBody);
    for (row, line) in (0i32..).zip(wrap(FontId::BioBody, body, text_w(), BIO_LINES)) {
        let at = Point::new(TEXT_X, first + row * BIO_STEP);
        text::draw_text(fb, FontId::BioBody, at, Align::Left, Gray4::BLACK, &line);
    }
}

/// Without widget data: the weekday and the day, centred.
pub(super) fn draw_fallback<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, today: Date) {
    let label = alloc::format!("{} {}", weekday_name(today), today.day);
    let (cx, cy) = SLOT.centre();
    let baseline = text::centre_baseline(FontId::DayHeader, cy);
    text::draw_text(
        fb,
        FontId::DayHeader,
        Point::new(cx, baseline),
        Align::Center,
        Gray4::BLACK,
        &label,
    );
}
