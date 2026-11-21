//! The vector drawing of an answer (PRD voice-ask section 10, VA-D8): circle, rect, line,
//! polygon and arc in four greys on the 1000 x 1000 canvas, scaled into a square area.
//!
//! Each pixel whose centre is in a shape gets the grey of the shape (no anti-aliasing, as the
//! icons, so the pixels are the same on every machine). Shapes are drawn in order, each with
//! its fill first and then its stroke. Pixels outside the area are not touched. The renderer
//! draws the first [`MAX_SHAPES`] shapes only, and stops before the shape that passes
//! [`MAX_POINTS`] (the parser rejects such drawings; this keeps the draw time in limits).
//! - Circle: stroke centred on the circle line. Rect: stroke inside the edges. Polygon: fill
//!   with the even-odd rule, closed stroke. These three use the stroke width [`STROKE`].
//! - Line and arc: stroke only, with their own width. Arc angles are in degrees, clockwise
//!   from 12 o'clock, from `start` to `end` (an `end` below `start` passes 12 o'clock).
//!
//! Short names (c, r, w, x, y) follow the geometry notation of `icons::shape`.
#![allow(clippy::many_single_char_names)]
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point as PxPoint;
use embedded_graphics_core::pixelcolor::Gray4;

use crate::ask::contract::{CANVAS, Drawing, Geometry, Grey, MAX_POINTS, MAX_SHAPES, Point};
use crate::framebuffer::{Area, FrameBuffer};
use crate::icons::{P, Shape};

/// Stroke width of circles, rects and polygons, in canvas units.
pub const STROKE: f32 = 10.0;

/// One part of a shape: the pixels to fill and their canvas box (top-left, bottom-right).
type Part = (Mark, (P, P));

/// The pixels of one part of a shape.
enum Mark {
    Prim(Shape),
    /// Even-odd fill of a closed polygon.
    Poly(Vec<P>),
    /// An arc from 12 o'clock over `frac` of a turn, turned clockwise by the angle with
    /// this sine and cosine.
    Turned {
        arc: Shape,
        c: P,
        sin: f32,
        cos: f32,
    },
}

impl Mark {
    /// The test of the points on the row at `y`. A polygon finds its edge crossings on the
    /// row once (even-odd rule: a point is inside when an odd count of them is right of it).
    fn row(&self, y: f32) -> impl Fn(f32) -> bool + '_ {
        let crossings = match self {
            Self::Poly(points) => crossings(points, y),
            _ => Vec::new(),
        };
        move |x| match self {
            Self::Prim(shape) => shape.contains(P(x, y)),
            Self::Poly(_) => crossings.iter().filter(|&&cx| x < cx).count() % 2 == 1,
            Self::Turned { arc, c, sin, cos } => {
                let (dx, dy) = (x - c.0, y - c.1);
                arc.contains(P(c.0 + dx * cos + dy * sin, c.1 - dx * sin + dy * cos))
            }
        }
    }
}

fn grey(g: Grey) -> Gray4 {
    match g {
        Grey::Black => Gray4::new(0),
        Grey::Dark => Gray4::new(5),
        Grey::Light => Gray4::new(10),
        Grey::White => Gray4::new(15),
    }
}

/// Draws the shapes of `drawing` in the largest square centred in `area`.
pub fn draw_drawing<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Area,
    drawing: &Drawing,
) {
    let area = square(area);
    let per_px = f32::from(CANVAS) / f32::from(area.w.max(1));
    let shapes = drawing
        .shapes
        .iter()
        .take(MAX_SHAPES)
        .scan(0, |points, shape| {
            *points += shape.geometry.point_count();
            (*points <= MAX_POINTS).then_some(shape)
        });
    for shape in shapes {
        let (fill, stroke) = parts(&shape.geometry);
        let fill = fill.zip(shape.fill.map(grey));
        let stroke = stroke.into_iter().map(|part| (part, grey(shape.stroke)));
        for (part, colour) in fill.into_iter().chain(stroke) {
            paint(fb, area, per_px, &part, colour);
        }
    }
}

/// The largest square centred in `area`.
fn square(area: Area) -> Area {
    let side = area.w.min(area.h);
    Area {
        x: area.x + (area.w - side) / 2,
        y: area.y + (area.h - side) / 2,
        w: side,
        h: side,
    }
}

/// Sets each screen pixel whose centre is in `shape` to `colour`. `bounds` is the box of the
/// shape (top-left, bottom-right) in pixels.
pub(super) fn paint_shape<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    shape: Shape,
    bounds: (P, P),
    colour: Gray4,
) {
    paint(fb, Area::FULL, 1.0, &(Mark::Prim(shape), bounds), colour);
}

/// Sets each pixel of `area` whose centre is in the mark of `part` to `colour`.
fn paint<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Area,
    per_px: f32,
    (mark, (lo, hi)): &Part,
    colour: Gray4,
) {
    let cols = span(lo.0, hi.0, per_px, area.w);
    for y in span(lo.1, hi.1, per_px, area.w) {
        let inside = mark.row(centre(y, per_px));
        let hits = cols
            .clone()
            .filter(|&x| inside(centre(x, per_px)))
            .map(|x| {
                let at = PxPoint::new(i32::from(area.x + x), i32::from(area.y + y));
                Pixel(at, colour)
            });
        let _ = fb.draw_iter(hits);
    }
}

/// The canvas position of the centre of pixel `i`.
fn centre(i: u16, per_px: f32) -> f32 {
    (f32::from(i) + 0.5) * per_px
}

/// The pixels (from the area start, `0..size`) whose centres can be in `lo..=hi`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 0..=size.
fn span(lo: f32, hi: f32, per_px: f32, size: u16) -> Range<u16> {
    let max = f32::from(size);
    let start = libm::floorf(lo / per_px).clamp(0.0, max) as u16;
    let end = libm::ceilf(hi / per_px).clamp(0.0, max) as u16;
    start..end
}

/// The fill (when the kind has one) and the stroke parts of a shape.
fn parts(g: &Geometry) -> (Option<Part>, Vec<Part>) {
    let f = f32::from;
    let prim = Mark::Prim;
    match g {
        Geometry::Circle { x, y, r } => {
            let (c, r) = (P(f(*x), f(*y)), f(*r));
            let ring = Shape::Ring { c, r, w: STROKE };
            let fill = prim(Shape::Disc { c, r });
            let stroke = (prim(ring), around(c, r + STROKE / 2.0));
            (Some((fill, around(c, r))), vec![stroke])
        }
        Geometry::Rect { x, y, w, h } => {
            let (x, y, w, h) = (f(*x), f(*y), f(*w), f(*h));
            let rad = 0.0;
            let lw = STROKE;
            let bounds = (P(x, y), P(x + w, y + h));
            let fill = prim(Shape::Rect { x, y, w, h, rad });
            let frame = prim(Shape::Frame {
                x,
                y,
                w,
                h,
                rad,
                lw,
            });
            (Some((fill, bounds)), vec![(frame, bounds)])
        }
        Geometry::Line { points, width } => {
            (None, segments(&canvas_points(points), f(*width), false))
        }
        Geometry::Polygon { points } => {
            let list = canvas_points(points);
            let stroke = segments(&list, STROKE, true);
            let bounds = hull(&list, 0.0);
            (Some((Mark::Poly(list), bounds)), stroke)
        }
        Geometry::Arc {
            x,
            y,
            r,
            start,
            end,
            width,
        } => {
            let (c, r, w) = (P(f(*x), f(*y)), f(*r), f(*width));
            let sweep = f(*end) - f(*start);
            let sweep = if sweep < 0.0 { sweep + 360.0 } else { sweep };
            let arc = Shape::Arc {
                c,
                r,
                w,
                frac: sweep / 360.0,
            };
            let angle = f(*start).to_radians();
            let (sin, cos) = (libm::sinf(angle), libm::cosf(angle));
            let turned = Mark::Turned { arc, c, sin, cos };
            (None, vec![(turned, around(c, r + w / 2.0))])
        }
    }
}

fn canvas_points(list: &[Point]) -> Vec<P> {
    list.iter()
        .map(|q| P(f32::from(q.x), f32::from(q.y)))
        .collect()
}

fn around(c: P, r: f32) -> (P, P) {
    (P(c.0 - r, c.1 - r), P(c.0 + r, c.1 + r))
}

fn hull(list: &[P], pad: f32) -> (P, P) {
    let start = (P(f32::MAX, f32::MAX), P(f32::MIN, f32::MIN));
    list.iter().fold(start, |(lo, hi), q| {
        (
            P(lo.0.min(q.0 - pad), lo.1.min(q.1 - pad)),
            P(hi.0.max(q.0 + pad), hi.1.max(q.1 + pad)),
        )
    })
}

/// Segments between the points, each with its own box; `closed` adds the segment from the last
/// point to the first.
fn segments(list: &[P], w: f32, closed: bool) -> Vec<Part> {
    let count = list.len().saturating_sub(usize::from(!closed));
    edges(list)
        .take(count)
        .map(|(&a, &b)| (Mark::Prim(Shape::Seg { a, b, w }), hull(&[a, b], w / 2.0)))
        .collect()
}

/// The x positions where the edges of the closed polygon cross the row at `y`.
fn crossings(list: &[P], y: f32) -> Vec<f32> {
    edges(list)
        .filter(|(a, b)| (a.1 > y) != (b.1 > y))
        .map(|(a, b)| a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1))
        .collect()
}

/// The pairs of neighbour points, and at the end the pair of the last and the first point.
fn edges(list: &[P]) -> impl Iterator<Item = (&P, &P)> {
    list.iter().zip(list.iter().cycle().skip(1))
}
