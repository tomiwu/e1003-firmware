//! Geometry of the icon primitives, in grid units (f32). Pure arithmetic: no `libm`.
//! Short names (p, c, r, w, x, y) follow the usual geometry notation.
#![allow(clippy::many_single_char_names)]

/// A point in grid units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct P(pub f32, pub f32);

impl P {
    fn sub(self, o: P) -> P {
        P(self.0 - o.0, self.1 - o.1)
    }

    fn dot(self, o: P) -> f32 {
        self.0 * o.0 + self.1 * o.1
    }

    /// z of the cross product. On a y-down screen, > 0 means `o` is clockwise from `self`.
    fn cross(self, o: P) -> f32 {
        self.0 * o.1 - self.1 * o.0
    }

    fn len2(self) -> f32 {
        self.dot(self)
    }
}

/// One primitive. Line widths are full widths; line ends are round.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// Line from `a` to `b`, width `w`, round ends.
    Seg { a: P, b: P, w: f32 },
    /// Circle line: centre, radius (to the middle of the line), width.
    Ring { c: P, r: f32, w: f32 },
    /// Filled circle.
    Disc { c: P, r: f32 },
    /// Filled rectangle with corner radius `rad`.
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rad: f32,
    },
    /// Rectangle frame drawn inside the rectangle, line width `lw`.
    Frame {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rad: f32,
        lw: f32,
    },
    /// Filled triangle.
    Tri { a: P, b: P, c: P },
    /// Circle line from 12 o'clock clockwise over `frac` (0..=1) of the circle, round ends.
    Arc { c: P, r: f32, w: f32, frac: f32 },
    /// Half circle line on the side of `dir` (a direction from the centre).
    Half { c: P, r: f32, w: f32, dir: P },
    /// Circle line limited to 45 degrees left and right of straight up (Wi-Fi fan).
    Fan { c: P, r: f32, w: f32 },
}

impl Shape {
    /// True when the point `p` (grid units) is inside the shape.
    #[must_use]
    pub fn contains(self, p: P) -> bool {
        match self {
            Shape::Seg { a, b, w } => seg_dist2(p, a, b) <= sq(w / 2.0),
            Shape::Ring { c, r, w } => in_ring(p, c, r, w),
            Shape::Disc { c, r } => p.sub(c).len2() <= r * r,
            Shape::Rect { x, y, w, h, rad } => in_rect(p, x, y, w, h, rad),
            Shape::Frame {
                x,
                y,
                w,
                h,
                rad,
                lw,
            } => in_frame(p, (x, y, w, h), rad, lw),
            Shape::Tri { a, b, c } => in_tri(p, a, b, c),
            Shape::Arc { c, r, w, frac } => in_arc(p, c, r, w, frac),
            Shape::Half { c, r, w, dir } => in_ring(p, c, r, w) && p.sub(c).dot(dir) >= 0.0,
            Shape::Fan { c, r, w } => in_fan(p, c, r, w),
        }
    }
}

fn sq(v: f32) -> f32 {
    v * v
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// Squared distance from `p` to the segment `a`-`b`.
fn seg_dist2(p: P, a: P, b: P) -> f32 {
    let ab = b.sub(a);
    let l2 = ab.len2();
    let t = if l2 > 0.0 {
        clamp01(p.sub(a).dot(ab) / l2)
    } else {
        0.0
    };
    p.sub(P(a.0 + ab.0 * t, a.1 + ab.1 * t)).len2()
}

fn in_ring(p: P, c: P, r: f32, w: f32) -> bool {
    let d2 = p.sub(c).len2();
    let inner = (r - w / 2.0).max(0.0);
    d2 >= sq(inner) && d2 <= sq(r + w / 2.0)
}

fn in_rect(p: P, x: f32, y: f32, w: f32, h: f32, rad: f32) -> bool {
    let inside = p.0 >= x && p.0 <= x + w && p.1 >= y && p.1 <= y + h;
    let dx = (x + rad - p.0).max(p.0 - (x + w - rad)).max(0.0);
    let dy = (y + rad - p.1).max(p.1 - (y + h - rad)).max(0.0);
    inside && dx * dx + dy * dy <= rad * rad
}

fn in_frame(p: P, (x, y, w, h): (f32, f32, f32, f32), rad: f32, lw: f32) -> bool {
    let inner = in_rect(
        p,
        x + lw,
        y + lw,
        w - 2.0 * lw,
        h - 2.0 * lw,
        (rad - lw).max(0.0),
    );
    in_rect(p, x, y, w, h, rad) && !inner
}

fn in_tri(p: P, a: P, b: P, c: P) -> bool {
    let d1 = b.sub(a).cross(p.sub(a));
    let d2 = c.sub(b).cross(p.sub(b));
    let d3 = a.sub(c).cross(p.sub(c));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

fn in_fan(p: P, c: P, r: f32, w: f32) -> bool {
    let v = p.sub(c);
    in_ring(p, c, r, w) && v.0.abs() <= -v.1
}

/// The point at `frac` of a turn clockwise from 12 o'clock, radius `r`.
#[must_use]
pub fn on_circle(c: P, r: f32, frac: f32) -> P {
    let a = frac * core::f32::consts::TAU;
    P(c.0 + r * sin(a), c.1 - r * cos(a))
}

fn in_arc(p: P, c: P, r: f32, w: f32, frac: f32) -> bool {
    if frac <= 0.0 {
        return false;
    }
    let caps = [on_circle(c, r, 0.0), on_circle(c, r, frac.min(1.0))];
    let cap = caps.iter().any(|e| p.sub(*e).len2() <= sq(w / 2.0));
    cap || (in_ring(p, c, r, w) && in_sweep(p.sub(c), on_circle(P(0.0, 0.0), 1.0, frac), frac))
}

/// True when the direction `v` lies within the clockwise sweep from up to `end`.
fn in_sweep(v: P, end: P, frac: f32) -> bool {
    let up = P(0.0, -1.0);
    if frac >= 1.0 {
        return true;
    }
    let after_start = up.cross(v) >= 0.0;
    let before_end = v.cross(end) >= 0.0;
    if frac <= 0.5 {
        after_start && before_end
    } else {
        after_start || before_end
    }
}

/// Sine for |x| <= 2 pi with a Taylor series after range reduction. Error < 1e-5.
#[must_use]
pub fn sin(x: f32) -> f32 {
    let pi = core::f32::consts::PI;
    let mut x = x;
    while x > pi {
        x -= 2.0 * pi;
    }
    while x < -pi {
        x += 2.0 * pi;
    }
    let half = pi / 2.0;
    if x > half {
        x = pi - x;
    } else if x < -half {
        x = -pi - x;
    }
    let x2 = x * x;
    x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0 * (1.0 - x2 / 72.0))))
}

/// Cosine, from [`sin`].
#[must_use]
pub fn cos(x: f32) -> f32 {
    sin(x + core::f32::consts::FRAC_PI_2)
}

/// Line segments along a cubic Bézier curve, `n` pieces.
pub fn bezier(p0: P, p1: P, p2: P, p3: P, n: u8, w: f32, out: &mut alloc::vec::Vec<Shape>) {
    let mut prev = p0;
    for i in 1..=n {
        let t = f32::from(i) / f32::from(n);
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        let next = P(
            a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
            a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
        );
        out.push(Shape::Seg {
            a: prev,
            b: next,
            w,
        });
        prev = next;
    }
}
