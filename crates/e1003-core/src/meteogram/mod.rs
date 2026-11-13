//! The hourly weather chart in the info slot (UI spec v6.0, sections 3.5 and 6.14): 64 px
//! weather icons, precipitation bars (grey 153), the temperature line (6 px, black), a 3 px
//! baseline, `HH:00` hour labels from the first hour every 6 hours, and min and max labels
//! at their hours that never touch the line, the bars or the baseline (issue 218). The axes
//! come from the data. Every pixel is inside the slot.

mod labels;
#[cfg(test)]
mod labels_tests;
mod scale;
#[cfg(test)]
mod tests;

use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::HourlyEntry;
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::Rect;
use crate::text::{self, FontId};
use crate::weather_now::icon_kind;

pub use labels::{CLEAR, HOUR_GAP, Label, hour_labels, hour_text, minmax_labels};
pub use scale::{
    ICON, ICON_TOP, PLOT, bar_height, cell_width, centre_x, icon_step, plot_in, precip_full,
    temp_range, temp_y, whole_degrees,
};
/// Width of the temperature line.
pub const LINE_W: i32 = 6;
/// Height of the baseline.
pub const BASE_H: i32 = 3;
/// Length of an hour tick below the baseline.
pub const TICK_H: i32 = 10;
/// Width of an hour tick.
pub const TICK_W: i32 = 3;
/// Grey of the precipitation bars (spec 1.2).
pub const BAR_GREY: u8 = 153;
/// Gap between the plot and a min or max label at the left of the plot (the last choice).
pub const LABEL_GAP: i32 = 12;

/// Grey level of the bars as a [`Gray4`] value (16 levels, step 17).
fn bar_colour() -> Gray4 {
    Gray4::new(BAR_GREY / 17)
}

/// The rectangle of a precipitation bar, or `None` for no rain.
#[must_use]
pub fn bar_rect(
    index: usize,
    count: usize,
    entry: &HourlyEntry,
    full: u16,
    plot: Rect,
) -> Option<Rect> {
    let height = bar_height(entry.precip_hundredths, full, plot);
    let cell = cell_width(count, plot);
    let width = (cell * 7 / 10).max(1);
    (height > 0).then(|| {
        let x = centre_x(index, count, plot) - width / 2;
        Rect::new(x, plot.y + plot.h - height, width, height)
    })
}

/// The points of the temperature line, one for each entry.
#[must_use]
pub fn line_points(hours: &[HourlyEntry], plot: Rect) -> Vec<Point> {
    let range = temp_range(hours);
    hours
        .iter()
        .enumerate()
        .map(|(i, h)| {
            Point::new(
                centre_x(i, hours.len(), plot),
                temp_y(h.temp_tenths, range, plot),
            )
        })
        .collect()
}

fn fill<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, r: Rect, colour: Gray4) {
    let _ = fb.fill_solid(&r.rectangle(), colour);
}

/// The column rectangles of a 6 px line between two points. Each column gets the span
/// between the row at its left edge and the row at its right edge.
fn segment_rects(a: Point, b: Point) -> impl Iterator<Item = Rect> {
    let dx = (b.x - a.x).max(1);
    let row = move |x: i32| a.y + (b.y - a.y) * (x - a.x) / dx;
    (a.x..b.x.max(a.x + 1)).map(move |x| {
        let (y0, y1) = (row(x), row(x + 1));
        let top = y0.min(y1) - LINE_W / 2;
        Rect::new(x - LINE_W / 2, top, LINE_W, (y0 - y1).abs() + LINE_W)
    })
}

/// The rectangles that make the temperature line through `points`.
#[must_use]
pub fn line_rects(points: &[Point]) -> Vec<Rect> {
    if let [only] = points {
        return segment_rects(*only, *only).collect();
    }
    points
        .iter()
        .zip(points.iter().skip(1))
        .flat_map(|(a, b)| segment_rects(*a, *b))
        .collect()
}

/// The 3 px baseline at the bottom of the plot.
#[must_use]
pub const fn baseline_rect(plot: Rect) -> Rect {
    Rect::new(plot.x, plot.y + plot.h - BASE_H, plot.w, BASE_H)
}

fn draw_line<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, points: &[Point]) {
    for r in line_rects(points) {
        fill(fb, r, Gray4::BLACK);
    }
}

fn draw_bars<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    hours: &[HourlyEntry],
    plot: Rect,
) {
    let full = precip_full(hours);
    for (i, h) in hours.iter().enumerate() {
        if let Some(r) = bar_rect(i, hours.len(), h, full, plot) {
            fill(fb, r, bar_colour());
        }
    }
}

fn draw_icons<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    hours: &[HourlyEntry],
    plot: Rect,
    area: Rect,
) {
    let step = icon_step(hours.len(), plot);
    for (i, h) in hours.iter().enumerate().step_by(step) {
        let x = centre_x(i, hours.len(), plot) - i32::from(ICON) / 2;
        let kind = icon_kind(h.code);
        let origin = Point::new(x, area.y + ICON_TOP);
        let _ = icons::draw(fb, Icon::Weather { kind }, origin, ICON, Style::NORMAL);
    }
}

/// Draws a label in its box.
fn draw_label<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, label: &Label, font: FontId) {
    let pos = label.origin();
    text::draw_text(fb, font, pos, text::Align::Left, Gray4::BLACK, &label.text);
}

fn draw_hours<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    hours: &[HourlyEntry],
    plot: Rect,
) {
    fill(fb, baseline_rect(plot), Gray4::BLACK);
    let base = plot.y + plot.h;
    let step = labels::hour_step(hours.len(), plot);
    for i in (0..hours.len()).step_by(step) {
        let x = centre_x(i, hours.len(), plot);
        let tick = Rect::new(x - TICK_W / 2, base, TICK_W, TICK_H);
        fill(fb, tick, Gray4::BLACK);
    }
    for label in hour_labels(hours, plot) {
        draw_label(fb, &label, FontId::ChartHour);
    }
}

fn draw_minmax<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    hours: &[HourlyEntry],
    plot: Rect,
) {
    for label in minmax_labels(hours, plot) {
        draw_label(fb, &label, FontId::ChartMinmax);
    }
}

/// Draws the chart into the slot. Call it after the slot background. An empty list draws
/// nothing.
pub fn draw_meteogram<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    hours: &[HourlyEntry],
    area: Rect,
) {
    if hours.is_empty() {
        return;
    }
    let plot = plot_in(area);
    draw_bars(fb, hours, plot);
    draw_hours(fb, hours, plot);
    draw_icons(fb, hours, plot, area);
    draw_line(fb, &line_points(hours, plot));
    draw_minmax(fb, hours, plot);
}
