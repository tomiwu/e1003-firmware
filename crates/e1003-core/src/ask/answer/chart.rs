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
const VALUE_GAP: i32 = 16;
const TEXT_GAP: u32 = 12;
const ZERO_LINE: i32 = 4;
const OUTLINE: i32 = 6;
const LINE_W: f32 = 8.0;
const DOT_R: i16 = 14;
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
    #[allow(clippy::cast_possible_truncation)]
    pub fn y(self, value: f64) -> i32 {
        let span = f64::from(PLOT_BOTTOM - PLOT_TOP);
        let down = (self.hi / 2.0 - value / 2.0) / (self.hi / 2.0 - self.lo / 2.0);
        let y = f64::from(PLOT_TOP) + libm::round(down * span);
        y.clamp(f64::from(PLOT_TOP), f64::from(PLOT_BOTTOM)) as i32
    }
}

/// The value as text: at most 2 decimals, a decimal comma and a minus sign (U+2212).
#[must_use]
pub fn value_text(value: f64) -> String {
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

fn value_baseline(y: i32, zero: i32, reach: i32, font: FontId) -> i32 {
    if y > zero {
        y + reach + VALUE_GAP + cap(font)
    } else {
        y - reach - VALUE_GAP
    }
}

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

fn px((x, y): (i32, i32)) -> P {
    P(to_f(x) + 0.5, to_f(y) + 0.5)
}

#[allow(clippy::cast_precision_loss)]
fn to_f(v: i32) -> f32 {
    v as f32
}
