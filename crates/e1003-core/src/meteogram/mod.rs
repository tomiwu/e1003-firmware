//! The hourly weather chart in the info slot (UI spec v6.0, sections 3.5 and 6.14): weather
//! icons at a fixed step, precipitation bars (grey 153), the temperature line (6 px, black),
//! a 3 px baseline, hour labels every 6 hours and min and max labels at the left. The axes
//! come from the data. Every pixel is inside the slot.

mod scale;
#[cfg(test)]
mod tests;

use alloc::format;
use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{HourlyEntry, Time};
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::Rect;
use crate::text::{self, Align, FontId};
use crate::weather_now::icon_kind;

pub use scale::{
    PLOT, bar_height, cell_width, centre_x, plot_in, precip_full, temp_range, temp_y, whole_degrees,
};

/// Weather icon size in the slot (spec 6.14).
pub const ICON: u16 = 48;
/// Top of the icon row, measured from the top of the slot.
pub const ICON_TOP: i32 = 16;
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
/// Gap between the min and max labels and the plot.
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

/// A 6 px line between two points. It walks the columns; each column gets the span between
/// the row at its left edge and the row at its right edge.
fn segment<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, a: Point, b: Point) {
    let dx = (b.x - a.x).max(1);
    let row = |x: i32| a.y + (b.y - a.y) * (x - a.x) / dx;
    for x in a.x..b.x.max(a.x + 1) {
        let (y0, y1) = (row(x), row(x + 1));
        let top = y0.min(y1) - LINE_W / 2;
        let h = (y0 - y1).abs() + LINE_W;
        fill(fb, Rect::new(x - LINE_W / 2, top, LINE_W, h), Gray4::BLACK);
    }
}

fn draw_line<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, points: &[Point]) {
    for pair in points.windows(2) {
        if let [a, b] = pair {
            segment(fb, *a, *b);
        }
    }
    if let [only] = points {
        segment(fb, *only, *only);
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
    for (i, h) in hours.iter().enumerate().step_by(scale::ICON_STEP) {
        let x = centre_x(i, hours.len(), plot) - i32::from(ICON) / 2;
        let kind = icon_kind(h.code);
        let origin = Point::new(x, area.y + ICON_TOP);
        let _ = icons::draw(fb, Icon::Weather { kind }, origin, ICON, Style::NORMAL);
    }
}

/// True for an entry that gets an hour label.
fn has_label(time: Time) -> bool {
    time.minute == 0 && time.hour.is_multiple_of(scale::LABEL_HOURS)
}

fn draw_hours<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    hours: &[HourlyEntry],
    plot: Rect,
) {
    let base = plot.y + plot.h;
    fill(
        fb,
        Rect::new(plot.x, base - BASE_H, plot.w, BASE_H),
        Gray4::BLACK,
    );
    let baseline = text::centre_baseline(FontId::ChartHour, base + TICK_H + 30);
    for (i, h) in hours.iter().enumerate().filter(|(_, h)| has_label(h.time)) {
        let x = centre_x(i, hours.len(), plot);
        fill(
            fb,
            Rect::new(x - TICK_W / 2, base, TICK_W, TICK_H),
            Gray4::BLACK,
        );
        let label = format!("{}", h.time.hour);
        let pos = Point::new(x, baseline);
        text::draw_text(
            fb,
            FontId::ChartHour,
            pos,
            Align::Center,
            Gray4::BLACK,
            &label,
        );
    }
}

fn draw_degrees<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    tenths: i16,
    range: (i16, i16),
    plot: Rect,
) {
    let label = format!("{}°", whole_degrees(tenths));
    let baseline = text::centre_baseline(FontId::ChartMinmax, temp_y(tenths, range, plot));
    let pos = Point::new(plot.x - LABEL_GAP, baseline);
    text::draw_text(
        fb,
        FontId::ChartMinmax,
        pos,
        Align::Right,
        Gray4::BLACK,
        &label,
    );
}

fn draw_minmax<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    hours: &[HourlyEntry],
    plot: Rect,
) {
    let range = temp_range(hours);
    let lo = hours.iter().map(|h| h.temp_tenths).min().unwrap_or(0);
    let hi = hours.iter().map(|h| h.temp_tenths).max().unwrap_or(0);
    draw_degrees(fb, hi, range, plot);
    if lo != hi {
        draw_degrees(fb, lo, range, plot);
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
