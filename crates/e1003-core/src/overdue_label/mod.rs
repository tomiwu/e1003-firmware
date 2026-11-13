//! The "PO TERMINIE" bar for an overdue payment (issue 182): white text on a black bar.
//!
//! The QR cards, the 7-day preview and the payment list call [`draw`]. The caller gives the
//! rectangle and the result of [`crate::contract::Payment::is_overdue`].

#[cfg(test)]
mod tests;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::framebuffer::FrameBuffer;
use crate::layout::Rect;
use crate::text::{self, Align, FontId};

/// Text on the bar.
pub const LABEL: &str = "PO TERMINIE";
/// Font of the bar: the card caption.
pub const FONT: FontId = FontId::CardSub;
/// Height of the bar in px.
pub const BAR_H: i32 = 48;
/// Space between the text and the bar ends.
const PAD_X: i32 = 12;
/// Space between the bar and the content next to it.
pub const GAP: i32 = 16;

/// Width of the bar in px.
#[must_use]
pub fn bar_w() -> i32 {
    i32::try_from(text::measure(FONT, LABEL)).unwrap_or(0) + 2 * PAD_X
}

/// The bar with its left end at `x` and its centre on `cy`.
#[must_use]
pub fn bar_at(x: i32, cy: i32) -> Rect {
    Rect::new(x, cy - BAR_H / 2, bar_w(), BAR_H)
}

/// The bar with its right end at `right` and its centre on `cy`.
#[must_use]
pub fn bar_to_right(right: i32, cy: i32) -> Rect {
    let w = bar_w();
    Rect::new(right - w, cy - BAR_H / 2, w, BAR_H)
}

/// Space that the bar and its gap take in a row: 0 when `overdue` is false.
#[must_use]
pub fn reserve(overdue: bool) -> i32 {
    if overdue { bar_w() + GAP } else { 0 }
}

/// Draws the bar in `rect` when `overdue` is true. Returns `overdue`.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    rect: Rect,
    overdue: bool,
) -> bool {
    if overdue {
        let _ = fb.fill_solid(&rect.rectangle(), Gray4::BLACK);
        let (cx, cy) = rect.centre();
        let at = Point::new(cx, text::centre_baseline(FONT, cy));
        text::draw_text(fb, FONT, at, Align::Center, Gray4::WHITE, LABEL);
    }
    overdue
}
