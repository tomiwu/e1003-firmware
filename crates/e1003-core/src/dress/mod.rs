mod atlas;
mod from_hourly;
mod pictures;
mod resolve;

#[cfg(test)]
mod atlas_tests;
#[cfg(test)]
mod from_hourly_tests;
#[cfg(test)]
mod tests;

pub use from_hourly::{MORNING_END, MORNING_START, from_hourly};
pub use resolve::{DressSource, dress_fetch_log, dress_for_day, dress_source, has_dress_for_day};

use alloc::vec::Vec;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{Dress, DressItem};
use crate::framebuffer::FrameBuffer;
use crate::icons::button;
use crate::layout::{self, Rect};
use crate::text::{self, Align, FontId};

pub use pictures::draw_icon;

pub const CARD_GAP: i32 = 16;
pub const HEADER_H: i32 = 64;
const HEADER_FONT: FontId = FontId::DayHeader;
const HEADER_MARK: u16 = 48;
const HEADER_TEXT_GAP: i32 = 12;
const BOTTOM_PAD: i32 = 16;
pub const LABEL_BAND_H: i32 = 40;
pub const BADGE_BAND_H: i32 = 28;
const BADGE_BAND_W: i32 = 52;
const PROBE_GAP: i32 = 6;
const TAKE_FRAME: u16 = 4;
const SKIP_FRAME: u16 = 2;
const ICON_PX_MIN: i32 = 24;
const ICON_PX_MAX: i32 = 240;
const ICON_PX_FALLBACK: u16 = 72;

fn positive_count(count: usize) -> Option<i32> {
    let n = i32::try_from(count).ok()?;
    (n > 0).then_some(n)
}

fn card_row_height(content: Rect) -> i32 {
    content.h - HEADER_H - BOTTOM_PAD
}

/// Card side length for `count` items inside `content` (#213).
///
/// `min((w − gaps) / n, h − header)`, using the inner width after side margins.
#[must_use]
pub fn card_side(content: Rect, count: usize) -> i32 {
    let Some(n) = positive_count(count) else {
        return 0;
    };
    let inner_w = content.w - 2 * layout::MARGIN;
    let gaps = (n - 1) * CARD_GAP;
    let by_w = if inner_w > gaps {
        (inner_w - gaps) / n
    } else {
        1
    };
    by_w.min(card_row_height(content)).max(1)
}

/// Icon pixel size inside a card of the given side length (about 3/5 of `card`).
#[must_use]
pub fn icon_px(card: i32) -> u16 {
    let raw = (card * 3) / 5;
    u16::try_from(raw.clamp(ICON_PX_MIN, ICON_PX_MAX)).unwrap_or(ICON_PX_FALLBACK)
}

/// Layout of icon cards for `n` items inside `content`.
#[must_use]
pub fn card_rects(content: Rect, count: usize) -> Vec<Rect> {
    let Some(n) = positive_count(count) else {
        return Vec::new();
    };
    let side = card_side(content, count);
    let total = n * side + (n - 1) * CARD_GAP;
    let mut x = content.x + (content.w - total) / 2;
    let y = content.y + HEADER_H + (card_row_height(content) - side) / 2;
    (0..count)
        .map(|_| {
            let r = Rect::new(x, y, side, side);
            x += side + CARD_GAP;
            r
        })
        .collect()
}

/// Bands where item labels or badges must not draw ink (#192 acceptance).
#[must_use]
pub fn forbidden_text_bands(content: Rect, count: usize) -> Vec<Rect> {
    card_rects(content, count)
        .into_iter()
        .flat_map(|card| {
            [
                Rect::new(card.x, card.y + card.h + PROBE_GAP, card.w, LABEL_BAND_H),
                Rect::new(
                    card.x + card.w - BADGE_BAND_W,
                    card.y - BADGE_BAND_H - PROBE_GAP,
                    BADGE_BAND_W,
                    BADGE_BAND_H,
                ),
            ]
        })
        .collect()
}

/// Paints the dress view and logs `slot: dress (n icons, icon-only)`.
pub fn draw_dress<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    dress: &Dress,
    content: Rect,
) {
    let n = dress.items.len();
    log::info!("slot: dress ({n} icons, icon-only)");
    draw_header(fb, content, dress.temp_c);
    for (card, item) in card_rects(content, n).into_iter().zip(dress.items.iter()) {
        draw_card(fb, card, *item);
    }
}

fn header_baseline(content: Rect) -> i32 {
    text::centre_baseline(HEADER_FONT, content.y + HEADER_H / 2)
}

#[must_use]
fn header_mark_origin(content: Rect) -> (i32, i32) {
    (
        content.x + layout::MARGIN,
        header_baseline(content) - i32::from(HEADER_MARK),
    )
}

fn draw_header<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, content: Rect, temp_c: i16) {
    let (mark_x, mark_y) = header_mark_origin(content);
    let _ = pictures::draw_clothes_mark(fb, Point::new(mark_x, mark_y), HEADER_MARK);
    let label = alloc::format!("{temp_c}° rano");
    let text_x = mark_x + i32::from(HEADER_MARK) + HEADER_TEXT_GAP;
    let baseline = header_baseline(content);
    let _ = text::draw_text(
        fb,
        HEADER_FONT,
        Point::new(text_x, baseline),
        Align::Left,
        Gray4::BLACK,
        &label,
    );
}

fn draw_card<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, card: Rect, item: DressItem) {
    let (fill, frame, depth) = if item.take {
        (Gray4::new(12), Gray4::BLACK, TAKE_FRAME)
    } else {
        (Gray4::WHITE, Gray4::new(5), SKIP_FRAME)
    };
    let _ = button(
        fb,
        card.rectangle(),
        layout::BUTTON_RADIUS,
        depth,
        fill,
        frame,
    );
    let side = icon_px(card.w);
    let (cx, cy) = card.centre();
    let half = i32::from(side) / 2;
    let _ = draw_icon(
        fb,
        item.icon,
        Point::new(cx - half, cy - half),
        side,
        item.take,
    );
}
