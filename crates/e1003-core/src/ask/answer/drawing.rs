//! The vector drawing of an answer (PRD voice-ask section 10, VA-D8): circle, rect, line,
//! polygon and arc in four greys on the 1000 x 1000 canvas, scaled into a square area.
//!
//! Each pixel whose centre is in a shape gets the grey of the shape (no anti-aliasing, as the
//! icons, so the pixels are the same on every machine). Shapes are drawn in order, each with
//! its fill first and then its stroke. Pixels outside the area are not touched.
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

use crate::ask::contract::{CANVAS, Drawing, Geometry, Grey, Point};
use crate::framebuffer::{Area, FrameBuffer};
use crate::icons::{P, Shape};

/// Stroke width of circles, rects and polygons, in canvas units.
pub const STROKE: f32 = 10.0;

/// One part of a shape that [`draw_drawing`] fills.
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
    fn contains(&self, p: P) -> bool {
        match self {
            Self::Prim(shape) => shape.contains(p),
            Self::Poly(points) => in_polygon(p, points),
            Self::Turned { arc, c, sin, cos } => {
                let (dx, dy) = (p.0 - c.0, p.1 - c.1);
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

/// Draws the shapes of `drawing` in `area` (square: the width is used for both sides).
pub fn draw_drawing<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Area,
    drawing: &Drawing,
) {
    let per_px = f32::from(CANVAS) / f32::from(area.w.max(1));
    for shape in &drawing.shapes {
        let (fill, stroke, (lo, hi)) = parts(&shape.geometry);
        let rows = span(lo.1, hi.1, per_px, area.w);
        let cols = span(lo.0, hi.0, per_px, area.w);
        let fill = fill.zip(shape.fill.map(grey));
        let all = fill
            .into_iter()
            .chain(stroke.into_iter().map(|m| (m, grey(shape.stroke))));
        for (mark, colour) in all {
            let pixels = rows.clone().flat_map(|y| cols.clone().map(move |x| (x, y)));
            let hits = pixels
                .filter(|&(x, y)| mark.contains(P(centre(x, per_px), centre(y, per_px))))
                .map(|(x, y)| {
                    let at = PxPoint::new(i32::from(area.x + x), i32::from(area.y + y));
                    Pixel(at, colour)
                });
            let _ = fb.draw_iter(hits);
        }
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

/// The fill (when the kind has one), the stroke parts and the canvas box of a shape.
fn parts(g: &Geometry) -> (Option<Mark>, Vec<Mark>, (P, P)) {
    let f = f32::from;
    let prim = Mark::Prim;
    match g {
        Geometry::Circle { x, y, r } => {
            let (c, r) = (P(f(*x), f(*y)), f(*r));
            let ring = Shape::Ring { c, r, w: STROKE };
            let fill = prim(Shape::Disc { c, r });
            (Some(fill), vec![prim(ring)], around(c, r + STROKE / 2.0))
        }
        Geometry::Rect { x, y, w, h } => {
            let (x, y, w, h) = (f(*x), f(*y), f(*w), f(*h));
            let frame = Shape::Frame {
                x,
                y,
                w,
                h,
                rad: 0.0,
                lw: STROKE,
            };
            let fill = prim(Shape::Rect {
                x,
                y,
                w,
                h,
                rad: 0.0,
            });
            (Some(fill), vec![prim(frame)], (P(x, y), P(x + w, y + h)))
        }
        Geometry::Line { points, width } => {
            let list = canvas_points(points);
            let w = f(*width);
            (None, segments(&list, w, false), hull(&list, w / 2.0))
        }
        Geometry::Polygon { points } => {
            let list = canvas_points(points);
            let (stroke, bounds) = (segments(&list, STROKE, true), hull(&list, STROKE / 2.0));
            (Some(Mark::Poly(list)), stroke, bounds)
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
            let sweep = end.checked_sub(*start).unwrap_or(end + 360 - start);
            let arc = Shape::Arc {
                c,
                r,
                w,
                frac: f(sweep) / 360.0,
            };
            let angle = f(*start).to_radians();
            let (sin, cos) = (libm::sinf(angle), libm::cosf(angle));
            (
                None,
                vec![Mark::Turned { arc, c, sin, cos }],
                around(c, r + w / 2.0),
            )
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

/// Segments between the points; `closed` adds the segment from the last point to the first.
fn segments(list: &[P], w: f32, closed: bool) -> Vec<Mark> {
    let count = list.len().saturating_sub(usize::from(!closed));
    let pairs = list.iter().zip(list.iter().cycle().skip(1)).take(count);
    pairs
        .map(|(a, b)| Mark::Prim(Shape::Seg { a: *a, b: *b, w }))
        .collect()
}

/// Even-odd test: the count of polygon edges that cross the ray to the left of `q` is odd.
fn in_polygon(q: P, list: &[P]) -> bool {
    let edges = list.iter().zip(list.iter().cycle().skip(1));
    let crossing = |(a, b): &(&P, &P)| {
        (a.1 > q.1) != (b.1 > q.1) && q.0 < a.0 + (q.1 - a.1) * (b.0 - a.0) / (b.1 - a.1)
    };
    edges.filter(crossing).count() % 2 == 1
}
