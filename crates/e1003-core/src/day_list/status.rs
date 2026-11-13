//! Status style of a day-list row (#202): a cancelled row is grey and struck through and has
//! a cancelled mark in the marker column; other status tokens are small grey tags.

use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use embedded_graphics_core::primitives::Rectangle;

use crate::event_status::Title;
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{self as l, Rect};
use crate::text::{self, Align, FontId};

use super::{fill, width};

/// Title, times, all-day label and strikethrough of a cancelled row.
pub(super) const CANCELLED_INK: Gray4 = Gray4::new(7);
/// Frame and text of a status tag.
pub(super) const TAG_INK: Gray4 = Gray4::new(6);
/// Diameter of the cancelled mark.
pub(super) const CANCEL_D: u16 = 30;
/// Ring line of the cancelled mark.
const CANCEL_LINE: u16 = 3;
/// Size of the cross in the cancelled mark.
const CANCEL_X: u16 = 16;
/// Height of the strikethrough line.
const STRIKE_H: i32 = 3;
/// Font of a status tag.
const TAG_FONT: FontId = FontId::CardSub;
/// Clear gap before a tag.
const TAG_GAP: i32 = 16;
/// Space between the tag frame and the tag text.
const TAG_PAD: i32 = 10;
/// Height of a tag frame.
const TAG_H: i32 = 44;
/// Frame line and corner radius of a tag.
const TAG_LINE: u16 = 2;
const TAG_RADIUS: u16 = 8;

/// One drawn title line: the left end of its baseline and its width.
#[derive(Debug, Clone, Copy)]
pub(super) struct Line {
    pub(super) at: Point,
    pub(super) w: i32,
}

/// Title, times and all-day label of a row that ended today (grey 85, #219 U3).
pub(super) const ENDED_INK: Gray4 = Gray4::new(5);
/// End time of a row that did not end (grey 51, #219 U4).
pub(super) const END_TIME_INK: Gray4 = Gray4::new(3);

/// The ink of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RowInk {
    /// Title, start time and all-day label.
    pub(super) main: Gray4,
    /// End time.
    pub(super) end: Gray4,
}

impl RowInk {
    const fn same(colour: Gray4) -> Self {
        Self {
            main: colour,
            end: colour,
        }
    }
}

/// The ink of a row: cancelled grey, else grey 85 when the row `ended`, else black with a
/// grey 51 end time.
pub(super) fn row_ink(title: &Title, ended: bool) -> RowInk {
    if title.is_cancelled() {
        RowInk::same(CANCELLED_INK)
    } else if ended {
        RowInk::same(ENDED_INK)
    } else {
        RowInk {
            main: Gray4::BLACK,
            end: END_TIME_INK,
        }
    }
}

/// Paints the status style over a drawn row with `markers` badges centred on `cy`.
pub(super) fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    title: &Title,
    markers: usize,
    cy: i32,
    lines: &[Line],
) {
    if title.is_cancelled() {
        draw_cancel_mark(fb, cancel_mark_centre(markers, cy));
        draw_strikes(fb, lines);
    }
    if let Some(&last) = lines.last() {
        draw_tags(fb, last, title.tags());
    }
}

/// A strikethrough on each title line.
fn draw_strikes<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, lines: &[Line]) {
    for line in lines {
        let y = strike_y(line.at.y);
        fill(fb, Rect::new(line.at.x, y, line.w, STRIKE_H), CANCELLED_INK);
    }
}

/// Top of the strikethrough of a title line with its baseline at `base`: the middle of the
/// lower-case letters.
pub(super) fn strike_y(base: i32) -> i32 {
    base - i32::from(text::px(FontId::EventTitle)) * 27 / 100
}

/// Centre of the cancelled mark: on the lower right corner of the last badge, or in the badge
/// place when the row has no badge.
pub(super) fn cancel_mark_centre(markers: usize, cy: i32) -> Point {
    let x0 = l::RIGHT_X + l::MARGIN;
    let Some(last) = markers.checked_sub(1) else {
        return Point::new(x0 + l::BADGE / 2, cy);
    };
    let last = i32::try_from(last).unwrap_or(0);
    Point::new(
        x0 + last * l::BADGE_STEP + l::BADGE,
        cy + l::BADGE / 2 - i32::from(CANCEL_D) / 2,
    )
}

/// A white disc with a black ring and a cross.
fn draw_cancel_mark<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, c: Point) {
    let _ = icons::disc(fb, c, CANCEL_D, Gray4::WHITE);
    let _ = icons::ring(fb, c, CANCEL_D, CANCEL_LINE, Gray4::BLACK);
    let half = i32::from(CANCEL_X) / 2;
    let at = c - Point::new(half, half);
    let _ = icons::draw(fb, Icon::Close, at, CANCEL_X, Style::NORMAL);
}

/// Paints the tags after `last` while they fit before [`l::TITLE_RIGHT`].
fn draw_tags<'a, B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    last: Line,
    tags: impl Iterator<Item = &'a str>,
) {
    let mut x = last.at.x + last.w + TAG_GAP;
    for tag in tags {
        let w = tag_w(tag);
        if x + w > l::TITLE_RIGHT {
            return;
        }
        draw_tag(fb, Point::new(x, last.at.y), w, tag);
        x += w + TAG_GAP;
    }
}

fn tag_w(tag: &str) -> i32 {
    width(text::measure(TAG_FONT, tag)) + 2 * TAG_PAD
}

/// One tag of width `w` at `at.x`, centred on the title line with its baseline at `at.y`.
fn draw_tag<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, at: Point, w: i32, tag: &str) {
    let mid = at.y - i32::from(text::px(FontId::EventTitle)) * 7 / 20;
    let size = Size::new(
        u32::try_from(w).unwrap_or(0),
        u32::try_from(TAG_H).unwrap_or(0),
    );
    let area = Rectangle::new(Point::new(at.x, mid - TAG_H / 2), size);
    let _ = icons::button(fb, area, TAG_RADIUS, TAG_LINE, Gray4::WHITE, TAG_INK);
    let base = text::centre_baseline(TAG_FONT, mid);
    let pos = Point::new(at.x + TAG_PAD, base);
    text::draw_text(fb, TAG_FONT, pos, Align::Left, TAG_INK, tag);
}
