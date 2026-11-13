//! Text labels of the meteogram (issue 218): `HH:00` hour labels under the baseline from the
//! first hour, and min and max labels at their hours. A min or max label never touches the
//! line, the bars, the baseline or the other label.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::geometry::Point;

use crate::contract::{HourlyEntry, Time};
use crate::layout::Rect;
use crate::text::{self, FontId};

use super::scale::{LABEL_HOURS, LEFT, cell_width, centre_x, steps, temp_range, temp_y};
use super::scale::{precip_full, whole_degrees};
use super::{LABEL_GAP, LINE_W, TICK_H, bar_rect, baseline_rect, line_points, line_rects};

/// Smallest space between a min or max label and a line, bar or baseline pixel.
const CLEAR: i32 = 6;
/// Smallest space between two hour labels.
pub const HOUR_GAP: i32 = 24;
/// Distance from the baseline down to the middle of the hour labels.
const HOUR_MID: i32 = TICK_H + 30;

/// Rows of antialiased ink above the cap height and below the baseline.
const INK_EDGE: i32 = 2;

/// A text, its font and the box that its pixels fill. The text starts at the left edge of
/// the box; its baseline is [`INK_EDGE`] rows above the bottom edge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// The text.
    pub text: String,
    /// The font of the text.
    pub font: FontId,
    /// The box of the text pixels.
    pub rect: Rect,
}

impl Label {
    /// The left end of the text baseline.
    #[must_use]
    pub const fn origin(&self) -> Point {
        Point::new(self.rect.x, self.rect.y + self.rect.h - INK_EDGE)
    }
}

/// The text of an hour label: `HH:MM` (`13:00` for a whole hour).
#[must_use]
pub fn hour_text(time: Time) -> String {
    format!("{:02}:{:02}", time.hour, time.minute)
}

/// Width of a text in px.
fn width(font: FontId, s: &str) -> i32 {
    i32::try_from(text::measure(font, s)).unwrap_or(0)
}

/// Height of digits and capitals, with [`INK_EDGE`] rows above and below.
fn cap_height(font: FontId) -> i32 {
    i32::from(text::px(font)) * 7 / 10 + 2 * INK_EDGE
}

/// The box of `s` with its middle at `centre`.
fn text_box(font: FontId, s: &str, centre: Point) -> Rect {
    let (w, h) = (width(font, s), cap_height(font));
    Rect::new(centre.x - w / 2, centre.y - h / 2, w, h)
}

/// Entries between two hour ticks: [`LABEL_HOURS`], or a multiple of it when a label and
/// [`HOUR_GAP`] are wider than [`LABEL_HOURS`] cells.
pub(super) fn hour_step(count: usize, plot: Rect) -> usize {
    let need = width(FontId::ChartHour, "00:00") + HOUR_GAP;
    let unit = cell_width(count, plot) * i32::from(LABEL_HOURS);
    steps(need, unit) * usize::from(LABEL_HOURS)
}

/// Hour labels: the first entry and every [`hour_step`] entries after it, centred under
/// their ticks. The last label moves left when it is wider than the plot end; it is not
/// shown when it then comes nearer than [`HOUR_GAP`] to the label before it.
#[must_use]
pub fn hour_labels(hours: &[HourlyEntry], plot: Rect) -> Vec<Label> {
    let y = plot.y + plot.h + HOUR_MID;
    let right = plot.x + plot.w;
    let step = hour_step(hours.len(), plot);
    let font = FontId::ChartHour;
    let mut out: Vec<Label> = Vec::new();
    for (i, h) in hours.iter().enumerate().step_by(step) {
        let text = hour_text(h.time);
        let mut rect = text_box(font, &text, Point::new(0, y));
        rect.x = (centre_x(i, hours.len(), plot) - rect.w / 2).min(right - rect.w);
        let clear = out
            .last()
            .is_none_or(|p| p.rect.x + p.rect.w + HOUR_GAP <= rect.x);
        if clear {
            out.push(Label { text, font, rect });
        }
    }
    out
}

/// True when the rectangles share a pixel.
pub(super) fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// True when `r` is inside the rows of `room` and `r` with [`CLEAR`] on each side meets no
/// box of `busy`.
fn is_free(r: Rect, room: Rect, busy: &[Rect]) -> bool {
    let near = Rect::new(r.x - CLEAR, r.y - CLEAR, r.w + 2 * CLEAR, r.h + 2 * CLEAR);
    let inside = r.y >= room.y && r.y + r.h <= room.y + room.h;
    inside && !busy.iter().any(|b| overlaps(near, *b))
}

/// A box of `w` x `h` next to the point `p`, on the side `(sx, sy)` (each -1, 0 or 1),
/// [`CLEAR`] px from the line edge. The box moves left or right to stay in `room`.
fn beside(point: Point, (w, h): (i32, i32), (sx, sy): (i32, i32), room: Rect) -> Rect {
    let reach = LINE_W / 2 + CLEAR;
    let left = point.x - w / 2 + sx * (reach + w - w / 2);
    let top = point.y - h / 2 + sy * (reach + h - h / 2);
    let left = left.clamp(room.x, room.x + room.w - w);
    Rect::new(left, top, w, h)
}

/// One min or max value: entry index, value, and the side to try first (-1 above, 1 below).
struct Extreme {
    index: usize,
    tenths: i16,
    side: i32,
}

/// The max (label above) and, when it is different, the min (label below).
fn extremes(hours: &[HourlyEntry]) -> Vec<Extreme> {
    let lo = hours.iter().map(|h| h.temp_tenths).min().unwrap_or(0);
    let hi = hours.iter().map(|h| h.temp_tenths).max().unwrap_or(0);
    let first = |t: i16| hours.iter().position(|h| h.temp_tenths == t).unwrap_or(0);
    let mut out = Vec::from([Extreme {
        index: first(hi),
        tenths: hi,
        side: -1,
    }]);
    if lo != hi {
        out.push(Extreme {
            index: first(lo),
            tenths: lo,
            side: 1,
        });
    }
    out
}

/// The line, the bars and the baseline.
pub(super) fn chart_boxes(hours: &[HourlyEntry], plot: Rect) -> Vec<Rect> {
    let mut boxes = line_rects(&line_points(hours, plot));
    let full = precip_full(hours);
    let count = hours.len();
    let bars = hours.iter().enumerate();
    boxes.extend(bars.filter_map(|(i, h)| bar_rect(i, count, h, full, plot)));
    boxes.push(baseline_rect(plot));
    boxes
}

/// The box of one min or max label: above (max) or below (min) its point, then at the
/// corners on that side, then right, then left, then at the other side; else at the left
/// of the plot at its height (the place before issue 218, where no chart pixel is).
fn place(e: &Extreme, hours: &[HourlyEntry], plot: Rect, busy: &[Rect]) -> Label {
    let font = FontId::ChartMinmax;
    let text = format!("{}°", whole_degrees(e.tenths));
    let y = temp_y(e.tenths, temp_range(hours), plot);
    let p = Point::new(centre_x(e.index, hours.len(), plot), y);
    let size = (width(font, &text), cap_height(font));
    let room = Rect::new(plot.x - LEFT, plot.y, plot.w + LEFT, plot.h);
    let s = e.side;
    let sides = [(0, s), (1, s), (-1, s), (1, 0), (-1, 0), (0, -s)];
    let fallback = Rect::new(plot.x - LABEL_GAP - size.0, y - size.1 / 2, size.0, size.1);
    let rect = sides
        .iter()
        .map(|side| beside(p, size, *side, room))
        .find(|r| is_free(*r, room, busy))
        .unwrap_or(fallback);
    Label { text, font, rect }
}

/// The max label and, when the min is different, the min label, at the hours of their
/// first entries. An empty list gives no labels.
#[must_use]
pub fn minmax_labels(hours: &[HourlyEntry], plot: Rect) -> Vec<Label> {
    if hours.is_empty() {
        return Vec::new();
    }
    let mut busy = chart_boxes(hours, plot);
    let mut out = Vec::new();
    for e in extremes(hours) {
        let label = place(&e, hours, plot, &busy);
        busy.push(label.rect);
        out.push(label);
    }
    out
}
