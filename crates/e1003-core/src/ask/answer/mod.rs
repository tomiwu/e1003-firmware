//! Answer screens (PRD voice-ask sections 6 and 10, VA-D8, VA-D10, VA-D11; ADR 0010
//! decision 7): the full-screen base (4 px frame, question header, child-safe mark, close mark)
//! and the `number`, `chart`, `picture` and `text` bodies. The answer gets a full GC16 refresh,
//! so text keeps its grey edges.

mod chart;
mod drawing;

#[cfg(test)]
mod tests;

use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

pub use chart::{
    CHART_FONTS, Chart, HIGHLIGHT, PLOT_BOTTOM, PLOT_TOP, Scale, draw_chart, value_text,
};
pub use drawing::{STROKE, draw_drawing};

use crate::ask::contract::{Answer, Drawing, Style};
use crate::ask::screens::{HEADER_FONT, RULE_H, RULE_Y};
use crate::framebuffer::{Area, FrameBuffer, HEIGHT, WIDTH};
use crate::icons::{self, Icon};
use crate::layout::Rect;
use crate::slot;
use crate::text::{self, Align, FontId};

/// Width of the black frame on all four sides.
pub const FRAME: i32 = 4;
/// Left and right margin of the header, the body and the close mark.
pub const MARGIN: i32 = 60;
/// Width and height of the child-safe mark (the Lucide "baby" icon).
pub const BABY_PX: u16 = 110;
/// Top of the child-safe mark. Its left edge is [`MARGIN`].
pub const BABY_Y: i32 = 42;
/// Left end of the question after the child-safe mark.
pub const CHILD_SAFE_TEXT_X: i32 = 215;
/// Size of the clock icon of the close mark.
pub const CLOSE_ICON_PX: u16 = 100;
/// Top of the close mark. Its left edge is [`MARGIN`].
pub const CLOSE_Y: i32 = 1264;
/// The text of the close mark: the answer closes after 3 minutes.
pub const CLOSE_TEXT: &str = "3 min";
/// The area of the drawing of a `number` answer, right of the number.
pub const DRAWING: Area = Area {
    x: 962,
    y: 240,
    w: 850,
    h: 850,
};
/// The area of the drawing of a `picture` answer: full width under the header, above the
/// caption. The square canvas is centred in it.
pub const PICTURE: Area = Area {
    x: 60,
    y: 230,
    w: 1752,
    h: 870,
};
/// The text fonts of a `text` answer, largest first. The text uses the first one in which it
/// fits on [`TEXT_LINES`] lines, else the last one, cut with an ellipsis.
pub const TEXT_FONTS: [FontId; 2] = [FontId::MonthTitle, FontId::EventTitle];
/// Most lines of a `text` answer.
pub const TEXT_LINES: usize = 4;
/// Width of a line of a `text` answer: margin to margin.
pub const TEXT_W: u32 = 1752;
/// The number fonts, largest first. The number uses the first one with all its glyphs.
pub const NUMBER_FONTS: [FontId; 3] = [
    FontId::CardAmountFull,
    FontId::WeatherNowFull,
    FontId::MonthTitle,
];

/// The child-safe mark: 4-bit coverage, left pixel in the high nibble. Generated from
/// `assets/icons/lucide-baby.svg` by `cargo run -p xtask -- icons`.
static BABY: &[u8] = include_bytes!("baby.4bpp");

const CLOSE_FONT: FontId = FontId::ButtonToday;
const UNIT_FONT: FontId = FontId::MonthTitle;
const CAPTION_FONT: FontId = FontId::EventTitle;
/// The middle of the body rows (the drawing area).
const BODY_MID_Y: i32 = 665;
const CAPTION_BASELINE: i32 = 1170;
const UNIT_GAP: i32 = 20;
/// The gap between the number column and the drawing area.
const COLUMN_GAP: i32 = 40;
/// The baseline step of the lines of a `text` answer.
const TEXT_STEP: i32 = 110;

/// Left end of the question: after the mark for child-safe answers, else at the margin.
#[must_use]
pub fn question_x(style: Style) -> i32 {
    match style {
        Style::ChildSafe => CHILD_SAFE_TEXT_X,
        Style::Regular => MARGIN,
    }
}

/// Draws the answer screen: the base, then the body of the answer type.
pub fn draw_answer<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    style: Style,
    question: &str,
    answer: &Answer,
) {
    draw_base(fb, style, question);
    match answer {
        Answer::Number {
            value,
            unit,
            drawing,
            caption,
        } => draw_number(fb, value, unit, drawing.as_ref(), caption),
        Answer::Chart {
            kind,
            labels,
            values,
            unit,
            highlight,
            caption,
        } => {
            let chart = Chart {
                kind: *kind,
                labels,
                values,
                unit,
                highlight: *highlight,
            };
            draw_chart(fb, &chart);
            draw_caption(fb, caption);
        }
        Answer::Picture { drawing, caption } => {
            draw_drawing(fb, PICTURE, drawing);
            draw_caption(fb, caption);
        }
        Answer::Text { text } => draw_text_answer(fb, text),
    }
}

/// Draws the base on the full screen: white, the frame, the mark (child-safe only), the
/// question on one line (cut with an ellipsis), the rule and the close mark.
pub fn draw_base<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    style: Style,
    question: &str,
) {
    let (w, h) = (i32::from(WIDTH), i32::from(HEIGHT));
    fill(fb, Rect::new(0, 0, w, h), Gray4::BLACK);
    fill(
        fb,
        Rect::new(FRAME, FRAME, w - 2 * FRAME, h - 2 * FRAME),
        Gray4::WHITE,
    );
    if style == Style::ChildSafe {
        draw_mask(fb, BABY, Point::new(MARGIN, BABY_Y), BABY_PX);
    }
    let x = question_x(style);
    let max_w = u32::try_from(w - x - MARGIN).unwrap_or(0);
    let line = text::fit_ellipsis(HEADER_FONT, question, max_w);
    let baseline = text::centre_baseline(HEADER_FONT, i32::from(RULE_Y) / 2);
    let at = Point::new(x, baseline);
    text::draw_text(fb, HEADER_FONT, at, Align::Left, Gray4::BLACK, &line);
    let rule = Rect::new(FRAME, i32::from(RULE_Y), w - 2 * FRAME, i32::from(RULE_H));
    fill(fb, rule, Gray4::BLACK);
    let clock = Point::new(MARGIN, CLOSE_Y);
    let _ = icons::draw(
        fb,
        Icon::Pending,
        clock,
        CLOSE_ICON_PX,
        icons::Style::NORMAL,
    );
    let mid = CLOSE_Y + i32::from(CLOSE_ICON_PX) / 2;
    let at = Point::new(
        MARGIN + i32::from(CLOSE_ICON_PX) + 24,
        text::centre_baseline(CLOSE_FONT, mid),
    );
    text::draw_text(fb, CLOSE_FONT, at, Align::Left, Gray4::BLACK, CLOSE_TEXT);
}

/// The largest of [`NUMBER_FONTS`] with a glyph for each character of `value`.
#[must_use]
pub fn number_font(value: &str) -> FontId {
    NUMBER_FONTS
        .into_iter()
        .find(|&f| value.chars().all(|c| text::has_glyph(f, c)))
        .unwrap_or(FontId::MonthTitle)
}

/// Draws the `number` body: the number and its unit on one baseline, the drawing in
/// [`DRAWING`] (the number is then centred in the column left of it, else on the screen),
/// and the caption on one line under the body.
pub fn draw_number<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    value: &str,
    unit: &str,
    drawing: Option<&Drawing>,
    caption: &str,
) {
    let centre_x = match drawing {
        Some(d) => {
            draw_drawing(fb, DRAWING, d);
            (MARGIN + i32::from(DRAWING.x) - COLUMN_GAP) / 2
        }
        None => i32::from(WIDTH) / 2,
    };
    let font = number_font(value);
    let gap = if unit.is_empty() { 0 } else { UNIT_GAP };
    let value_w = width(text::measure(font, value));
    let total = value_w + gap + width(text::measure(UNIT_FONT, unit));
    let left = centre_x - total / 2;
    let baseline = text::centre_baseline(font, BODY_MID_Y);
    let at = Point::new(left, baseline);
    text::draw_text(fb, font, at, Align::Left, Gray4::BLACK, value);
    let unit_at = Point::new(left + value_w + gap, baseline);
    text::draw_text(fb, UNIT_FONT, unit_at, Align::Left, Gray4::BLACK, unit);
    draw_caption(fb, caption);
}

/// The font and the lines of a `text` answer: word wrap to [`TEXT_W`], at most [`TEXT_LINES`]
/// lines, in the largest of [`TEXT_FONTS`] that shows all words. In the last font a text that
/// does not fit ends with an ellipsis on the last line.
#[must_use]
pub fn text_lines(text: &str) -> (FontId, Vec<String>) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let wrap = |font| (font, slot::wrap(font, text, TEXT_W, TEXT_LINES));
    TEXT_FONTS
        .into_iter()
        .map(wrap)
        .find(|(_, lines)| lines.join(" ") == words.join(" "))
        .unwrap_or_else(|| wrap(FontId::EventTitle))
}

/// Draws the `text` body: the lines from the left margin, centred as a block in the body rows.
fn draw_text_answer<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, text: &str) {
    let (font, lines) = text_lines(text);
    let rows = i32::try_from(lines.len()).unwrap_or(0);
    let first = text::centre_baseline(font, BODY_MID_Y) - (rows - 1) * TEXT_STEP / 2;
    for (row, line) in (0..).zip(&lines) {
        let at = Point::new(MARGIN, first + row * TEXT_STEP);
        text::draw_text(fb, font, at, Align::Left, Gray4::BLACK, line);
    }
}

/// Draws the caption on one line under the body, cut with an ellipsis.
fn draw_caption<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, caption: &str) {
    let max_w = u32::from(WIDTH) - 2 * MARGIN.unsigned_abs();
    let line = text::fit_ellipsis(CAPTION_FONT, caption, max_w);
    let at = Point::new(i32::from(WIDTH) / 2, CAPTION_BASELINE);
    text::draw_text(fb, CAPTION_FONT, at, Align::Center, Gray4::BLACK, &line);
}

fn width(w: u32) -> i32 {
    i32::try_from(w).unwrap_or(i32::MAX)
}

fn fill<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, r: Rect, colour: Gray4) {
    let _ = fb.fill_solid(&r.rectangle(), colour);
}

/// Mixes black into a `size` x `size` packed 4-bit coverage mask at `origin`.
fn draw_mask<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    mask: &[u8],
    origin: Point,
    size: u16,
) {
    let stride = usize::from(size).div_ceil(2);
    for (y, row) in (0..i32::from(size)).zip(mask.chunks(stride)) {
        for x in 0..size {
            let point = origin + Point::new(i32::from(x), y);
            fb.blend(point, Gray4::BLACK.luma(), text::coverage_at(row, x));
        }
    }
}
