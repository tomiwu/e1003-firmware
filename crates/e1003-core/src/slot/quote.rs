//! Quote, bio and fallback views of the slot (UI spec v6.0, section 3.5).

use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{Date, Quote};
use crate::day_list::weekday_name;
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{MARGIN, Rect};
use crate::text::{self, Align, FontId};

/// ⓘ size and the size of the touch targets.
const INFO: u16 = 64;
const TARGET: i32 = 88;
/// Bio header height, body step and line count.
const BIO_HEADER: i32 = 88;
const BIO_STEP: i32 = 57;
const BIO_LINES: usize = 6;
/// ✕ size.
const CLOSE: u16 = 52;
/// Quote line step (interlinia 70) and line count.
const QUOTE_STEP: i32 = 70;
const QUOTE_LINES: usize = 3;
/// Offset of the opening mark baseline from the slot top.
const MARK_TOP: i32 = 46;
/// Offset of the first quote line from the slot top.
const QUOTE_TOP_OFF: i32 = 62;

fn text_x(area: Rect) -> i32 {
    area.x + MARGIN
}

fn text_w(area: Rect) -> i32 {
    area.w - 2 * MARGIN
}

/// Touch target of the author row (whole row, at least 88 high).
pub(super) fn author_row(area: Rect) -> Rect {
    let row = Rect::new(area.x, area.y + area.h - MARGIN - 64, area.w, 64);
    let (_, cy) = row.centre();
    Rect::new(area.x, cy - TARGET / 2, area.w, TARGET)
}

/// Touch target of ✕ in the bio header.
pub(super) fn close_target(area: Rect) -> Rect {
    Rect::new(area.x + area.w - TARGET, area.y, TARGET, TARGET)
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

pub(super) fn draw_quote<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Rect,
    q: &Quote,
) {
    let tw = u32::try_from(text_w(area)).unwrap_or(0);
    text::draw_text(
        fb,
        FontId::QuoteMark,
        Point::new(text_x(area), area.y + MARK_TOP),
        Align::Left,
        Gray4::BLACK,
        "„",
    );
    let first = area.y + QUOTE_TOP_OFF + text::ascent(FontId::Quote);
    for (row, line) in (0i32..).zip(wrap(FontId::Quote, &q.text, tw, QUOTE_LINES)) {
        let at = Point::new(text_x(area), first + row * QUOTE_STEP);
        text::draw_text(fb, FontId::Quote, at, Align::Left, Gray4::BLACK, &line);
    }
    let (_, cy) = author_row(area).centre();
    let info_w = if q.bio.is_some() { TARGET } else { 0 };
    let author_w = u32::try_from(text_w(area) - info_w).unwrap_or(0);
    let author = text::fit_ellipsis(FontId::Author, &alloc::format!("— {}", q.author), author_w);
    let baseline = text::centre_baseline(FontId::Author, cy);
    text::draw_text(
        fb,
        FontId::Author,
        Point::new(text_x(area), baseline),
        Align::Left,
        Gray4::BLACK,
        &author,
    );
    if q.bio.is_some() {
        let cx = area.x + area.w - MARGIN - 44;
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

pub(super) fn draw_bio<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Rect,
    q: &Quote,
) {
    let tw = u32::try_from(text_w(area)).unwrap_or(0);
    let header_cy = area.y + BIO_HEADER / 2;
    let title_w = u32::try_from(text_w(area) - TARGET).unwrap_or(0);
    let title = text::fit_ellipsis(FontId::BioTitle, &q.author, title_w);
    let baseline = text::centre_baseline(FontId::BioTitle, header_cy);
    text::draw_text(
        fb,
        FontId::BioTitle,
        Point::new(text_x(area), baseline),
        Align::Left,
        Gray4::BLACK,
        &title,
    );
    let (cx, cy) = close_target(area).centre();
    let half = i32::from(CLOSE / 2);
    let _ = icons::draw(
        fb,
        Icon::Close,
        Point::new(cx - half, cy - half),
        CLOSE,
        Style::NORMAL,
    );
    let body = q.bio.as_deref().unwrap_or("");
    let first = area.y + BIO_HEADER + text::ascent(FontId::BioBody);
    for (row, line) in (0i32..).zip(wrap(FontId::BioBody, body, tw, BIO_LINES)) {
        let at = Point::new(text_x(area), first + row * BIO_STEP);
        text::draw_text(fb, FontId::BioBody, at, Align::Left, Gray4::BLACK, &line);
    }
}

/// Without widget data: the weekday and the day, centred.
pub(super) fn draw_fallback<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Rect,
    today: Date,
) {
    let label = alloc::format!("{} {}", weekday_name(today), today.day);
    let (cx, cy) = area.centre();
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
