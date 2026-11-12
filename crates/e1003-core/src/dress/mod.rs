//! Icon-only "Jak się ubrać" view in the lower widget (issue #192).

mod from_hourly;
mod pictures;
mod resolve;
mod shape_sets;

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

/// Card side length in pixels.
pub const CARD: i32 = 120;
/// Gap between icon cards.
pub const CARD_GAP: i32 = 16;
/// Icon size inside a card.
pub const ICON: u16 = 72;
/// Height reserved under each card for forbidden item-name labels (host tests).
pub const LABEL_BAND_H: i32 = 40;
/// Badge band height at the top of a card (for "weź" / "nie trzeba" probes).
pub const BADGE_BAND_H: i32 = 28;
/// Gap between a card edge and a probe band.
const PROBE_GAP: i32 = 6;

/// Layout of icon cards for `n` items inside `content`.
#[must_use]
pub fn card_rects(content: Rect, count: usize) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let n = i32::try_from(count).unwrap_or(0);
    let total = n * CARD + (n - 1) * CARD_GAP;
    let mut x = content.x + (content.w - total) / 2;
    let y = content.y + content.h - CARD - 32;
    (0..count)
        .map(|_| {
            let r = Rect::new(x, y, CARD, CARD);
            x += CARD + CARD_GAP;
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
                Rect::new(card.x, card.y + CARD + PROBE_GAP, card.w, LABEL_BAND_H),
                Rect::new(
                    card.x + card.w - 52,
                    card.y - BADGE_BAND_H - PROBE_GAP,
                    52,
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
    let temp_y = content.y + 48;
    let temp = alloc::format!("{}°", dress.temp_c);
    let _ = text::draw_text(
        fb,
        FontId::WeatherNowFull,
        Point::new(content.x + layout::MARGIN, temp_y),
        Align::Left,
        Gray4::BLACK,
        &temp,
    );
    for (card, item) in card_rects(content, n).into_iter().zip(dress.items.iter()) {
        draw_card(fb, card, *item);
    }
}

fn draw_card<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, card: Rect, item: DressItem) {
    let (fill, frame, depth) = if item.take {
        (Gray4::new(12), Gray4::BLACK, 0)
    } else {
        (Gray4::WHITE, Gray4::new(5), 2)
    };
    let _ = button(
        fb,
        card.rectangle(),
        layout::BUTTON_RADIUS,
        depth,
        fill,
        frame,
    );
    let (cx, cy) = card.centre();
    let half = i32::from(ICON) / 2;
    let _ = draw_icon(
        fb,
        item.icon,
        Point::new(cx - half, cy - half),
        ICON,
        item.take,
    );
}
