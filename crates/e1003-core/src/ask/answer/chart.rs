//! The `chart` body (PRD voice-ask sections 6 and 10): a bar chart or a line chart with 2-12
//! points in the body area under the header.
//!
//! - One slot of equal width for each point, from margin to margin. The label is centred
//!   under the slot, the value over the bar or point (under it for a negative value).
//! - The scale goes from the smallest value (or zero) at [`PLOT_BOTTOM`] to the largest value
//!   (or zero) at [`PLOT_TOP`]. A black zero line goes across the plot.
//! - Bars are black. The highlighted bar or point is light grey with a black outline.
//! - Labels and values use the largest of [`CHART_FONTS`] in which all of them fit the slot.
//!   The unit is shown once, at the top left.
use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::drawing::paint_shape;
use super::{MARGIN, fill};
use crate::ask::contract::ChartKind;
use crate::framebuffer::{FrameBuffer, WIDTH};
use crate::icons::{P, Shape};
use crate::layout::Rect;
use crate::text::{self, Align, FontId};

/// The y of the largest value.
pub const PLOT_TOP: i32 = 380;
/// The y of the smallest value.
pub const PLOT_BOTTOM: i32 = 940;
/// The label and value fonts, largest first.
pub const CHART_FONTS: [FontId; 4] = [
    FontId::MonthTitle,
    FontId::ButtonToday,
    FontId::BioTitle,
    FontId::CardSub,
];
/// The grey of the highlighted bar or point.
pub const HIGHLIGHT: u8 = 10;

const UNIT_BASELINE: i32 = 270;
const LABEL_BASELINE: i32 = 1090;
/// The space between a bar end (or a point) and its value.
const VALUE_GAP: i32 = 16;
/// The space between two labels or two values.
const TEXT_GAP: u32 = 12;
const ZERO_LINE: i32 = 4;
const OUTLINE: i32 = 6;
const LINE_W: f32 = 8.0;
const DOT_R: i16 = 14;
/// The outer radius of the highlighted point. Its light inside has [`HIGHLIGHT_IN`].
const HIGHLIGHT_R: i16 = 26;
const HIGHLIGHT_IN: i16 = 18;

/// The data of a chart answer.
#[derive(Debug, Clone, Copy)]
pub struct Chart<'a> {
    pub kind: ChartKind,
    pub labels: &'a [String],
    pub values: &'a [f64],
    pub unit: &'a str,
    pub highlight: Option<usize>,
}

/// Maps values to the rows from [`PLOT_TOP`] to [`PLOT_BOTTOM`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    lo: f64,
    hi: f64,
}

impl Scale {
    /// The scale from `min(0, values)` to `max(0, values)`. All zero gives 0 to 1.
    #[must_use]
    pub fn new(values: &[f64]) -> Self {
        let lo = values.iter().copied().fold(0.0, f64::min);
        let hi = values.iter().copied().fold(0.0, f64::max);
        let hi = if hi > lo { hi } else { lo + 1.0 };
        Self { lo, hi }
    }

    /// The row of `value`, clamped to the plot.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // Clamped to PLOT_TOP..=PLOT_BOTTOM.
    pub fn y(self, value: f64) -> i32 {
        // Halve first, so that values near `f64::MAX` do not overflow.
        let span = f64::from(PLOT_BOTTOM - PLOT_TOP);
        let down = (self.hi / 2.0 - value / 2.0) / (self.hi / 2.0 - self.lo / 2.0);
        let y = f64::from(PLOT_TOP) + libm::round(down * span);
        y.clamp(f64::from(PLOT_TOP), f64::from(PLOT_BOTTOM)) as i32
    }
}

/// The value as text: at most 2 decimals, a decimal comma and a minus sign (U+2212).
#[must_use]
pub fn value_text(value: f64) -> String {
    // Large values have no decimals, and `value * 100` must not overflow. `+ 0.0` makes -0 0.
    let rounded = if value.abs() < 1e15 {
        libm::round(value * 100.0) / 100.0
    } else {
        value
    } + 0.0;
    alloc::format!("{rounded}")
        .replace('.', ",")
        .replace('-', "−")
}

/// Draws the chart in the body area.
pub fn draw_chart<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, chart: &Chart) {
    let scale = Scale::new(chart.values);
    let count = i32::try_from(chart.values.len()).unwrap_or(1).max(1);
    let slot = (i32::from(WIDTH) - 2 * MARGIN) / count;
    let values: Vec<String> = chart.values.iter().map(|&v| value_text(v)).collect();
    let max_w = u32::try_from(slot).unwrap_or(0).saturating_sub(TEXT_GAP);
    let font = chart_font(chart.labels, &values, max_w);
    let zero = scale.y(0.0);
    let centres = (0..count).map(|i| MARGIN + slot * i + slot / 2);
    let points: Vec<(i32, i32)> = centres
        .zip(chart.values.iter().map(|&v| scale.y(v)))
        .collect();
    if chart.kind == ChartKind::Line {
        draw_line(fb, &points);
    }
    let texts = chart.labels.iter().zip(&values);
    for (i, (&(x, y), (label, value))) in points.iter().zip(texts).enumerate() {
        let marked = chart.highlight == Some(i);
        let reach = draw_mark(fb, chart.kind, (x, y), (zero, slot), marked);
        let at = Point::new(x, value_baseline(y, zero, reach, font));
        draw_cut(fb, font, at, value, max_w);
        draw_cut(fb, font, Point::new(x, LABEL_BASELINE), label, max_w);
    }
    let line = Rect::new(
        MARGIN,
        zero - ZERO_LINE / 2,
        i32::from(WIDTH) - 2 * MARGIN,
        ZERO_LINE,
    );
    fill(fb, line, Gray4::BLACK);
    let at = Point::new(MARGIN, UNIT_BASELINE);
    text::draw_text(fb, font, at, Align::Left, Gray4::BLACK, chart.unit);
}

/// Draws the bar (from the `zero` row, `slot` wide) or the point at `(x, y)`. Returns the
/// distance from `y` to the outer edge of the point (0 for a bar).
fn draw_mark<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    kind: ChartKind,
    (x, y): (i32, i32),
    (zero, slot): (i32, i32),
    marked: bool,
) -> i32 {
    match kind {
        ChartKind::Bar => {
            let bar = Rect::new(
                x - slot * 3 / 10,
                y.min(zero),
                slot * 3 / 5,
                (y - zero).abs(),
            );
            draw_bar(fb, bar, marked);
            0
        }
        ChartKind::Line => draw_dot(fb, (x, y), marked),
    }
}

/// The baseline of the value: over the mark, or under it for a value below zero.
fn value_baseline(y: i32, zero: i32, reach: i32, font: FontId) -> i32 {
    if y > zero {
        y + reach + VALUE_GAP + cap(font)
    } else {
        y - reach - VALUE_GAP
    }
}

/// The first of [`CHART_FONTS`] in which each text is at most `max_w` wide.
fn chart_font(labels: &[String], values: &[String], max_w: u32) -> FontId {
    CHART_FONTS
        .into_iter()
        .find(|&f| {
            let fits = |t: &String| text::measure(f, t) <= max_w;
            labels.iter().all(fits) && values.iter().all(fits)
        })
        .unwrap_or(FontId::CardSub)
}

fn cap(font: FontId) -> i32 {
    i32::from(text::px(font)) * 7 / 10
}

/// Draws `s` centred at `at`, cut with an ellipsis to `max_w`.
fn draw_cut<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    at: Point,
    s: &str,
    max_w: u32,
) {
    let line = text::fit_ellipsis(font, s, max_w);
    text::draw_text(fb, font, at, Align::Center, Gray4::BLACK, &line);
}

fn draw_bar<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, bar: Rect, marked: bool) {
    fill(fb, bar, Gray4::BLACK);
    if marked {
        let inner = Rect::new(
            bar.x + OUTLINE,
            bar.y + OUTLINE,
            bar.w - 2 * OUTLINE,
            bar.h - 2 * OUTLINE,
        );
        fill(fb, inner, Gray4::new(HIGHLIGHT));
    }
}

fn draw_line<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, points: &[(i32, i32)]) {
    let pad = LINE_W / 2.0;
    for (&a, &b) in points.iter().zip(points.iter().skip(1)) {
        let (a, b) = (px(a), px(b));
        let lo = P(a.0.min(b.0) - pad, a.1.min(b.1) - pad);
        let hi = P(a.0.max(b.0) + pad, a.1.max(b.1) + pad);
        paint_shape(fb, Shape::Seg { a, b, w: LINE_W }, (lo, hi), Gray4::BLACK);
    }
}

/// Draws the point at `at`. Returns its outer radius.
fn draw_dot<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    at: (i32, i32),
    marked: bool,
) -> i32 {
    let c = px(at);
    let disc = |fb: &mut FrameBuffer<B>, r: i16, grey: u8| {
        let r = f32::from(r);
        let bounds = (P(c.0 - r, c.1 - r), P(c.0 + r, c.1 + r));
        paint_shape(fb, Shape::Disc { c, r }, bounds, Gray4::new(grey));
    };
    let r = if marked { HIGHLIGHT_R } else { DOT_R };
    disc(fb, r, 0);
    if marked {
        disc(fb, HIGHLIGHT_IN, HIGHLIGHT);
    }
    i32::from(r)
}

/// The centre of the pixel at `(x, y)`.
fn px((x, y): (i32, i32)) -> P {
    P(to_f(x) + 0.5, to_f(y) + 0.5)
}

#[allow(clippy::cast_precision_loss)] // Screen coordinates, far below 2^24.
fn to_f(v: i32) -> f32 {
    v as f32
}
