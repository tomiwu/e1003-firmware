//! Ask state cards and the question header strip (PRD voice-ask section 6, VA-D16, VA-D20).
//!
//! Layout only. The icons are drawn with primitives (ADR 0006), so the pixels are the same
//! on every machine. A card is drawn over the calendar in [`CARD`]; the strip is drawn in
//! [`HEADER_STRIP`]. Pixels outside these areas are not touched.

#[cfg(test)]
mod tests;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::ask::contract::ErrorScreen;
pub use crate::ask::session::{CARD, HEADER_STRIP};
use crate::ask::session::{Phase, State};
use crate::framebuffer::{Area, FrameBuffer, WIDTH};
use crate::icons::{self, Ink, P, Prim, Shape, Style};
use crate::layout::Rect;
use crate::text::{self, Align, FontId};

/// Width of the black card border.
pub const BORDER: i32 = 10;
/// The question font: DM Sans Bold 60 px. The issue asks for the existing atlas size nearest
/// to 80 px; the larger DM Sans Bold strikes (68, 72, 84 px) have digits only, so 60 px is the
/// largest size with all letters.
pub const HEADER_FONT: FontId = FontId::MonthTitle;
/// Left and right margin of the question text.
pub const HEADER_MARGIN: i32 = 48;
/// The widest question line in px.
pub const HEADER_TEXT_W: u32 = WIDTH as u32 - 2 * HEADER_MARGIN.unsigned_abs();
/// Top row of the 10 px rule under the question.
pub const RULE_Y: u16 = 190;
/// Height of the rule.
pub const RULE_H: u16 = 10;

/// One state card (icons only, no text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    /// Listening, wait: microphone in a ring and the stop hint.
    Wait,
    /// Speech: filled microphone, 10 static level bars and the stop hint.
    Speech,
    /// Thinking: hourglass.
    Thinking,
    /// No speech: microphone in a ring, crossed.
    NoSpeech,
    /// Server error: Wi-Fi arcs, crossed.
    ServerError,
}

/// The card of a session state, or `None` when the state shows no card.
#[must_use]
pub fn card_for(state: State) -> Option<Card> {
    match state {
        State::Recording(Phase::Wait) => Some(Card::Wait),
        State::Recording(Phase::Speech) => Some(Card::Speech),
        State::Thinking { .. } | State::ThinkingWithQuestion { .. } => Some(Card::Thinking),
        State::ErrorCard { screen, .. } => Some(error_card(screen)),
        State::Answer { .. } | State::Closed => None,
    }
}

fn error_card(screen: ErrorScreen) -> Card {
    match screen {
        ErrorScreen::NoSpeech => Card::NoSpeech,
        ErrorScreen::ServerError => Card::ServerError,
    }
}

/// Draws the card in [`CARD`]: a 10 px black border, white inside, and the icons.
pub fn draw_card<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, card: Card) {
    let outer = rect(CARD);
    let inner = Rect::new(
        outer.x + BORDER,
        outer.y + BORDER,
        outer.w - 2 * BORDER,
        outer.h - 2 * BORDER,
    );
    let _ = fb.fill_solid(&outer.rectangle(), Gray4::BLACK);
    let _ = fb.fill_solid(&inner.rectangle(), Gray4::WHITE);
    for (part, prims) in parts(card) {
        let bounds = Rect::new(outer.x + part.x, outer.y + part.y, part.w, part.h);
        let _ = icons::paint(fb, bounds.rectangle(), 1.0, &prims, Style::NORMAL);
    }
}

/// The question line: the full question, or its longest start with an ellipsis.
#[must_use]
pub fn header_line(question: &str) -> String {
    text::fit_ellipsis(HEADER_FONT, question, HEADER_TEXT_W)
}

/// Draws the question header strip in [`HEADER_STRIP`]: white, the question on one line and
/// the rule. Every pixel of the strip is black or white, for a DU refresh (VA-D16).
pub fn draw_header<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, question: &str) {
    let _ = fb.fill_solid(&rect(HEADER_STRIP).rectangle(), Gray4::WHITE);
    let baseline = text::centre_baseline(HEADER_FONT, i32::from(RULE_Y) / 2);
    let line = header_line(question);
    text::draw_text(
        fb,
        HEADER_FONT,
        Point::new(HEADER_MARGIN, baseline),
        Align::Left,
        Gray4::BLACK,
        &line,
    );
    to_black_and_white(
        fb,
        Area {
            h: RULE_Y,
            ..HEADER_STRIP
        },
    );
    let rule = Area {
        y: RULE_Y,
        h: RULE_H,
        ..HEADER_STRIP
    };
    let _ = fb.fill_solid(&rect(rule).rectangle(), Gray4::BLACK);
}

/// Sets each pixel of `area` to black (luma < 8) or white, in place (no buffer for the strip).
fn to_black_and_white<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, area: Area) {
    for y in area.y..area.y.saturating_add(area.h) {
        for x in area.x..area.x.saturating_add(area.w) {
            if let Some(luma) = fb.pixel(x, y) {
                let p = Point::new(i32::from(x), i32::from(y));
                let _ = fb.draw_iter([Pixel(p, black_or_white(luma))]);
            }
        }
    }
}

fn black_or_white(luma: Gray4) -> Gray4 {
    if luma.luma() < 8 {
        Gray4::BLACK
    } else {
        Gray4::WHITE
    }
}

fn rect(area: Area) -> Rect {
    Rect::new(
        i32::from(area.x),
        i32::from(area.y),
        i32::from(area.w),
        i32::from(area.h),
    )
}

/// The icon parts of a card: a box in card coordinates and its shapes in box coordinates.
fn parts(card: Card) -> Vec<(Rect, Vec<Prim>)> {
    let hint = (Rect::new(200, 660, 580, 160), stop_hint());
    match card {
        Card::Wait => vec![(Rect::new(200, 130, 400, 400), mic_in_ring()), hint],
        Card::Speech => vec![(Rect::new(80, 130, 640, 400), speech()), hint],
        Card::Thinking => vec![(Rect::new(200, 200, 400, 500), hourglass())],
        Card::NoSpeech => vec![(
            Rect::new(200, 250, 400, 400),
            crossed(mic_in_ring(), P(71.0, 71.0), P(329.0, 329.0)),
        )],
        Card::ServerError => vec![(
            Rect::new(150, 250, 500, 400),
            crossed(wifi(), P(70.0, 50.0), P(430.0, 370.0)),
        )],
    }
}

fn ink(shape: Shape) -> Prim {
    (shape, Ink::Main)
}

fn seg(a: P, b: P, w: f32) -> Prim {
    ink(Shape::Seg { a, b, w })
}

/// A filled rectangle with the corner radius `rad`.
fn block(x: f32, y: f32, (w, h): (f32, f32), rad: f32) -> Prim {
    ink(Shape::Rect { x, y, w, h, rad })
}

fn tri(a: P, b: P, c: P) -> Prim {
    ink(Shape::Tri { a, b, c })
}

/// Line width of the icon strokes.
const LINE: f32 = 14.0;

/// A microphone around the centre `c`: capsule, holder, stem and base.
fn mic(c: P, filled: bool) -> Vec<Prim> {
    let (left, top) = (c.0 - 50.0, c.1 - 130.0);
    let capsule = if filled {
        block(left, top, (100.0, 180.0), 50.0)
    } else {
        ink(Shape::Frame {
            x: left,
            y: top,
            w: 100.0,
            h: 180.0,
            rad: 50.0,
            lw: LINE,
        })
    };
    let foot = c.1 + 120.0;
    let holder = Shape::Half {
        c: P(c.0, c.1 - 10.0),
        r: 85.0,
        w: LINE,
        dir: P(0.0, 1.0),
    };
    vec![
        capsule,
        ink(holder),
        seg(P(c.0, c.1 + 82.0), P(c.0, foot), LINE),
        seg(P(c.0 - 50.0, foot), P(c.0 + 50.0, foot), LINE),
    ]
}

/// The outline microphone in a ring, in a 400 x 400 box.
fn mic_in_ring() -> Vec<Prim> {
    let c = P(200.0, 200.0);
    let mut prims = mic(c, false);
    prims.push(ink(Shape::Ring {
        c,
        r: 183.0,
        w: LINE,
    }));
    prims
}

/// Heights of the static level bars, from the outer bar to the bar next to the microphone.
const BAR_HEIGHTS: [f32; 5] = [90.0, 140.0, 220.0, 170.0, 110.0];

/// The filled microphone with five level bars on each side, in a 640 x 400 box.
fn speech() -> Vec<Prim> {
    let mut prims = mic(P(320.0, 200.0), true);
    let mut x = 40.0;
    for h in BAR_HEIGHTS {
        prims.push(block(x, 200.0 - h / 2.0, (20.0, h), 10.0));
        prims.push(block(620.0 - x, 200.0 - h / 2.0, (20.0, h), 10.0));
        x += 34.0;
    }
    prims
}

/// The stop hint: a stop square in a ring and an arrow to the right edge, in a 580 x 160 box.
fn stop_hint() -> Vec<Prim> {
    vec![
        ink(Shape::Ring {
            c: P(80.0, 80.0),
            r: 66.0,
            w: 12.0,
        }),
        block(50.0, 50.0, (60.0, 60.0), 4.0),
        seg(P(180.0, 80.0), P(520.0, 80.0), LINE),
        tri(P(570.0, 80.0), P(515.0, 45.0), P(515.0, 115.0)),
    ]
}

/// The hourglass with sand, in a 400 x 500 box.
fn hourglass() -> Vec<Prim> {
    let neck = P(200.0, 250.0);
    vec![
        seg(P(70.0, 20.0), P(330.0, 20.0), 20.0),
        seg(P(70.0, 480.0), P(330.0, 480.0), 20.0),
        seg(P(100.0, 30.0), neck, 16.0),
        seg(P(300.0, 30.0), neck, 16.0),
        seg(neck, P(100.0, 470.0), 16.0),
        seg(neck, P(300.0, 470.0), 16.0),
        tri(P(150.0, 90.0), P(250.0, 90.0), P(200.0, 205.0)),
        seg(neck, P(200.0, 360.0), 6.0),
        tri(P(130.0, 455.0), P(270.0, 455.0), P(200.0, 360.0)),
    ]
}

/// The Wi-Fi fan: a dot and three arcs, in a 500 x 400 box.
fn wifi() -> Vec<Prim> {
    let c = P(250.0, 340.0);
    let fan = |r: f32| ink(Shape::Fan { c, r, w: 34.0 });
    vec![
        fan(100.0),
        fan(200.0),
        fan(300.0),
        ink(Shape::Disc { c, r: 26.0 }),
    ]
}

/// Adds a slash from `a` to `b` over the shapes, with a white gap on each side of it.
fn crossed(mut prims: Vec<Prim>, a: P, b: P) -> Vec<Prim> {
    let (dx, dy) = ((b.0 - a.0) / 10.0, (b.1 - a.1) / 10.0);
    let gap = Shape::Seg {
        a: P(a.0 + dx, a.1 + dy),
        b: P(b.0 - dx, b.1 - dy),
        w: 48.0,
    };
    prims.push((gap, Ink::Paper));
    prims.push(seg(a, b, 18.0));
    prims
}
