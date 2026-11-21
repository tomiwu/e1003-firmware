//! Text drawing with the pre-rendered 4-bit glyph atlas.
//!
//! `cargo run -p xtask -- fonts` makes the atlas from the fonts in `assets/fonts/` and the
//! roles in [`ROLES`]. A text position is the left end of the baseline for [`Align::Left`],
//! the middle for [`Align::Center`] and the right end for [`Align::Right`].
use alloc::string::String;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use embedded_graphics_core::primitives::Rectangle;

use crate::framebuffer::FrameBuffer;

#[allow(clippy::unreadable_literal)] // Generated tables: offsets are plain numbers.
mod atlas_gen;
mod roles;

pub use roles::{ASCII, EXTRA, Face, FontId, POLISH, ROLES, Role};

use atlas_gen::{ATLAS, GLYPHS, ROLE_STRIKE, STRIKES};

/// The character that [`fit_ellipsis`] adds.
pub const ELLIPSIS: char = '…';

/// Horizontal alignment of a text at its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// The position is the left end.
    Left,
    /// The position is the middle.
    Center,
    /// The position is the right end.
    Right,
}

/// One face at one size in the atlas.
#[derive(Debug)]
pub(crate) struct Strike {
    px: u16,
    ascent: i16,
    descent: i16,
    line: u16,
    first: u16,
    count: u16,
}

/// One glyph bitmap in the atlas.
#[derive(Debug)]
pub(crate) struct Glyph {
    ch: char,
    offset: u32,
    w: u16,
    h: u16,
    left: i16,
    top: i16,
    advance: u16,
}

const fn s(px: u16, ascent: i16, descent: i16, line: u16, first: u16, count: u16) -> Strike {
    Strike {
        px,
        ascent,
        descent,
        line,
        first,
        count,
    }
}

const fn g(ch: char, offset: u32, w: u16, h: u16, left: i16, top: i16, advance: u16) -> Glyph {
    Glyph {
        ch,
        offset,
        w,
        h,
        left,
        top,
        advance,
    }
}

/// Bytes in the glyph atlas.
#[must_use]
pub fn atlas_bytes() -> usize {
    ATLAS.len()
}

fn strike(font: FontId) -> Option<&'static Strike> {
    let index = ROLE_STRIKE.get(font as usize)?;
    STRIKES.get(usize::from(*index))
}

fn glyph(font: FontId, ch: char) -> Option<&'static Glyph> {
    let s = strike(font)?;
    let first = usize::from(s.first);
    let all = GLYPHS.get(first..first + usize::from(s.count))?;
    all.binary_search_by_key(&ch, |g| g.ch)
        .ok()
        .and_then(|i| all.get(i))
}

/// Tells if the atlas has a glyph for `ch` in this role.
#[must_use]
pub fn has_glyph(font: FontId, ch: char) -> bool {
    glyph(font, ch).is_some()
}

/// The pixel size of a role.
#[must_use]
pub fn px(font: FontId) -> u16 {
    strike(font).map_or(0, |s| s.px)
}

/// Pixels from the baseline up to the top of the line.
#[must_use]
pub fn ascent(font: FontId) -> i32 {
    strike(font).map_or(0, |s| i32::from(s.ascent))
}

/// Pixels from the baseline down to the bottom of the line (zero or negative).
#[must_use]
pub fn descent(font: FontId) -> i32 {
    strike(font).map_or(0, |s| i32::from(s.descent))
}

/// Baseline that puts digits and capitals around `centre_y`: half the cap height (0.7 of
/// the size for DM Sans and IBM Plex Serif) below the centre.
#[must_use]
pub fn centre_baseline(font: FontId, centre_y: i32) -> i32 {
    centre_y + i32::from(px(font)) * 7 / 20
}

/// The default distance between two baselines.
#[must_use]
pub fn line_height(font: FontId) -> u32 {
    strike(font).map_or(0, |s| u32::from(s.line))
}

/// The advance width of one character. A missing glyph has the width of the box glyph.
#[must_use]
pub fn advance(font: FontId, ch: char) -> u32 {
    glyph(font, ch).map_or_else(|| box_width(font), |g| u32::from(g.advance))
}

fn box_width(font: FontId) -> u32 {
    u32::from(px(font)) / 2
}

/// The width of a text in pixels.
#[must_use]
pub fn measure(font: FontId, text: &str) -> u32 {
    text.chars().map(|ch| advance(font, ch)).sum()
}

/// The text, or its longest start that fits in `max_w` with [`ELLIPSIS`] added.
/// Spaces before the ellipsis are removed. Gives an empty text if the ellipsis does not fit.
#[must_use]
pub fn fit_ellipsis(font: FontId, text: &str, max_w: u32) -> String {
    if measure(font, text) <= max_w {
        return String::from(text);
    }
    let Some(room) = max_w.checked_sub(advance(font, ELLIPSIS)) else {
        return String::new();
    };
    let end = text
        .char_indices()
        .scan(0, |width, (i, ch)| {
            *width += advance(font, ch);
            Some((i + ch.len_utf8(), *width))
        })
        .take_while(|(_, width)| *width <= room)
        .last()
        .map_or(0, |(end, _)| end);
    let mut out = String::from(text.get(..end).unwrap_or_default().trim_end());
    out.push(ELLIPSIS);
    out
}

/// Draws a text on its baseline. Returns the text width.
///
/// The glyph coverage mixes `colour` with the frame pixel under it, so light text on a dark
/// background works. A character without a glyph is drawn as a box (no panic).
pub fn draw_text<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    pos: Point,
    align: Align,
    colour: Gray4,
    text: &str,
) -> u32 {
    let width = measure(font, text);
    let mut x = pos.x - align_offset(align, width);
    for ch in text.chars() {
        draw_char(fb, font, Point::new(x, pos.y), colour, ch);
        x += i32::try_from(advance(font, ch)).unwrap_or(0);
    }
    width
}

/// Draws a black text with each atlas pixel as a `scale` x `scale` block (issue 308: the
/// atlas has no full-text strike larger than 60 px). Returns the scaled width. A character
/// without a glyph takes the scaled box width and is not drawn.
pub fn draw_text_scaled<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    pos: Point,
    align: Align,
    scale: u8,
    text: &str,
) -> u32 {
    let s = u32::from(scale.max(1));
    let width = measure(font, text) * s;
    let mut x = pos.x - align_offset(align, width);
    for ch in text.chars() {
        if let Some(g) = glyph(font, ch) {
            draw_glyph_scaled(fb, g, Point::new(x, pos.y), Gray4::BLACK, s);
        }
        x += i32::try_from(advance(font, ch) * s).unwrap_or(0);
    }
    width
}

/// The largest scale from `max_scale` down to 1 at which `text` is at most `max_w` wide.
#[must_use]
pub fn fit_scale(font: FontId, text: &str, max_w: u32, max_scale: u8) -> u8 {
    let w = measure(font, text);
    (1..=max_scale)
        .rev()
        .find(|&s| w * u32::from(s) <= max_w)
        .unwrap_or(1)
}

fn align_offset(align: Align, width: u32) -> i32 {
    let width = i32::try_from(width).unwrap_or(i32::MAX);
    match align {
        Align::Left => 0,
        Align::Center => width / 2,
        Align::Right => width,
    }
}

fn draw_char<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    origin: Point,
    colour: Gray4,
    ch: char,
) {
    match glyph(font, ch) {
        Some(g) => draw_glyph(fb, g, origin, colour),
        None => draw_box(fb, font, origin, colour),
    }
}

fn draw_glyph<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    g: &Glyph,
    origin: Point,
    colour: Gray4,
) {
    let Some((stride, data)) = glyph_data(g) else {
        return;
    };
    let top_left = origin + Point::new(i32::from(g.left), -i32::from(g.top));
    for (y, row) in (0..i32::from(g.h)).zip(data.chunks(stride.max(1))) {
        for x in 0..g.w {
            let coverage = coverage_at(row, x);
            let point = top_left + Point::new(i32::from(x), y);
            fb.blend(point, colour.luma(), coverage);
        }
    }
}

/// The row stride and the packed atlas rows of `g`; `None` when the rows are not in the atlas.
fn glyph_data(g: &Glyph) -> Option<(usize, &'static [u8])> {
    let stride = usize::from(g.w).div_ceil(2);
    let start = usize::try_from(g.offset).ok()?;
    let data = ATLAS.get(start..start.saturating_add(stride * usize::from(g.h)))?;
    Some((stride, data))
}

/// [`draw_glyph`] with each atlas pixel as a `scale` x `scale` block. The home screens keep
/// the unscaled loop, which is faster.
fn draw_glyph_scaled<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    g: &Glyph,
    origin: Point,
    colour: Gray4,
    scale: u32,
) {
    let Some((stride, data)) = glyph_data(g) else {
        return;
    };
    let s = i32::try_from(scale).unwrap_or(1);
    let top_left = origin + Point::new(i32::from(g.left) * s, -i32::from(g.top) * s);
    for (y, row) in (0..i32::from(g.h)).zip(data.chunks(stride.max(1))) {
        for x in 0..g.w {
            let coverage = coverage_at(row, x);
            let corner = top_left + Point::new(i32::from(x) * s, y * s);
            blend_block(fb, corner, s, colour.luma(), coverage);
        }
    }
}

fn blend_block<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    corner: Point,
    s: i32,
    luma: u8,
    coverage: u8,
) {
    for dy in 0..s {
        for dx in 0..s {
            fb.blend(corner + Point::new(dx, dy), luma, coverage);
        }
    }
}

/// The 4-bit coverage of pixel `x` in a packed row.
pub(crate) fn coverage_at(row: &[u8], x: u16) -> u8 {
    let byte = row.get(usize::from(x / 2)).copied().unwrap_or(0);
    if x.is_multiple_of(2) {
        byte >> 4
    } else {
        byte & 0x0F
    }
}

/// The box glyph: a 2 px frame of cap height inside the box advance.
fn draw_box<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    origin: Point,
    colour: Gray4,
) {
    let w = box_width(font).saturating_sub(4);
    let h = u32::from(px(font)) * 7 / 10;
    let top_left = origin + Point::new(2, -i32::try_from(h).unwrap_or(0));
    let sides = [
        Rectangle::new(top_left, Size::new(w, 2)),
        Rectangle::new(
            top_left + Point::new(0, i32::try_from(h).unwrap_or(0) - 2),
            Size::new(w, 2),
        ),
        Rectangle::new(top_left, Size::new(2, h)),
        Rectangle::new(
            top_left + Point::new(i32::try_from(w).unwrap_or(0) - 2, 0),
            Size::new(2, h),
        ),
    ];
    for side in &sides {
        let Ok(()) = fb.fill_solid(side, colour);
    }
}

#[cfg(test)]
mod tests;
