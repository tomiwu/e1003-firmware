//! The black `TEST` tag for test payment data (issue 217): white text on a black box, at least
//! 40 px high. The payment list, the full QR card, the collapsed card and the slot views draw
//! it when [`crate::contract::Payment::test`] is true.

#[cfg(test)]
mod tests;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::framebuffer::FrameBuffer;
use crate::layout::Rect;
use crate::text::{self, Align, FontId};

/// Text in the tag.
pub const LABEL: &str = "TEST";
/// Font of the tag.
pub const FONT: FontId = FontId::BioTitle;
/// Height of the tag in px.
pub const TAG_H: i32 = 56;
/// Space between the text and the tag ends.
const PAD_X: i32 = 16;
/// Space between the tag and the content next to it.
pub const GAP: i32 = 16;

/// Width of the tag in px.
#[must_use]
pub fn tag_w() -> i32 {
    i32::try_from(text::measure(FONT, LABEL)).unwrap_or(0) + 2 * PAD_X
}

/// The tag with its left end at `x` and its centre on `cy`.
#[must_use]
pub fn tag_at(x: i32, cy: i32) -> Rect {
    Rect::new(x, cy - TAG_H / 2, tag_w(), TAG_H)
}

/// The tag with its right end at `right` and its centre on `cy`.
#[must_use]
pub fn tag_to_right(right: i32, cy: i32) -> Rect {
    tag_at(right - tag_w(), cy)
}

/// Draws the tag in `rect` when `test` is true. Returns the painted rectangle.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    rect: Rect,
    test: bool,
) -> Option<Rect> {
    if !test {
        return None;
    }
    let _ = fb.fill_solid(&rect.rectangle(), Gray4::BLACK);
    let (cx, cy) = rect.centre();
    let at = Point::new(cx, text::centre_baseline(FONT, cy));
    text::draw_text(fb, FONT, at, Align::Center, Gray4::WHITE, LABEL);
    Some(rect)
}
