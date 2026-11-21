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

type Part = (Mark, (P, P));

enum Mark {
    Prim(Shape),
    Poly(Vec<P>),
    Turned {
        arc: Shape,
        c: P,
        sin: f32,
        cos: f32,
    },
}

impl Mark {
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

fn square(area: Area) -> Area {
    let side = area.w.min(area.h);
    Area {
        x: area.x + (area.w - side) / 2,
        y: area.y + (area.h - side) / 2,
        w: side,
        h: side,
    }
}

pub(super) fn paint_shape<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    shape: Shape,
    bounds: (P, P),
    colour: Gray4,
) {
    paint(fb, Area::FULL, 1.0, &(Mark::Prim(shape), bounds), colour);
}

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

fn centre(i: u16, per_px: f32) -> f32 {
    (f32::from(i) + 0.5) * per_px
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn span(lo: f32, hi: f32, per_px: f32, size: u16) -> Range<u16> {
    let max = f32::from(size);
    let start = libm::floorf(lo / per_px).clamp(0.0, max) as u16;
    let end = libm::ceilf(hi / per_px).clamp(0.0, max) as u16;
    start..end
}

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

fn segments(list: &[P], w: f32, closed: bool) -> Vec<Part> {
    let count = list.len().saturating_sub(usize::from(!closed));
    edges(list)
        .take(count)
        .map(|(&a, &b)| (Mark::Prim(Shape::Seg { a, b, w }), hull(&[a, b], w / 2.0)))
        .collect()
}

fn crossings(list: &[P], y: f32) -> Vec<f32> {
    edges(list)
        .filter(|(a, b)| (a.1 > y) != (b.1 > y))
        .map(|(a, b)| a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1))
        .collect()
}

fn edges(list: &[P]) -> impl Iterator<Item = (&P, &P)> {
    list.iter().zip(list.iter().cycle().skip(1))
}
