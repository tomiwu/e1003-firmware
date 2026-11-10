//! Weather pictures (UI spec v6.0, section 6.14). Rain follows the spec outline in a 100 grid
//! (line 8). The other pictures use the sizes of the old `weather_draw.h` in a 96 grid
//! (centre 48, 48), drawn with filled primitives.

use alloc::vec::Vec;

use super::shape::{P, Shape};
use super::{Ink, Prim, ink, poly, seg};

/// One weather picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherKind {
    /// Sun.
    Clear,
    /// Sun behind a cloud.
    PartlyCloudy,
    /// Cloud (overcast and unknown codes).
    Cloudy,
    /// Three bars.
    Fog,
    /// Cloud with rain lines.
    Rain,
    /// Cloud with flakes.
    Snow,
    /// Cloud with a bolt.
    Thunder,
}

/// Grid size: 100 for rain (spec outline), 96 for the others.
pub(super) const fn grid(kind: WeatherKind) -> u16 {
    match kind {
        WeatherKind::Rain => 100,
        _ => 96,
    }
}

const D: f32 = core::f32::consts::FRAC_1_SQRT_2;

/// Unit vectors of the 8 sun rays, clockwise from up.
const RAYS: [(f32, f32); 8] = [
    (0.0, -1.0),
    (D, -D),
    (1.0, 0.0),
    (D, D),
    (0.0, 1.0),
    (-D, D),
    (-1.0, 0.0),
    (-D, -D),
];

/// Spec rain cloud: base line and three arcs (r16, r22, r14) as points.
const RAIN_OUTLINE: [(f32, f32); 19] = [
    (74.0, 62.0),
    (81.8, 59.3),
    (87.3, 53.1),
    (89.0, 45.0),
    (86.3, 37.2),
    (80.1, 31.7),
    (72.0, 30.0),
    (66.8, 22.3),
    (58.8, 17.4),
    (49.5, 16.3),
    (40.6, 19.2),
    (33.7, 25.4),
    (30.0, 34.0),
    (22.9, 35.4),
    (17.4, 40.2),
    (15.0, 47.0),
    (16.4, 54.1),
    (21.2, 59.6),
    (28.0, 62.0),
];

pub(super) fn shapes(kind: WeatherKind) -> Vec<Prim> {
    match kind {
        WeatherKind::Clear => sun(),
        WeatherKind::PartlyCloudy => {
            let mut v = ink(&[Shape::Disc {
                c: P(58.0, 34.0),
                r: 22.0,
            }]);
            v.extend(cloud(42.0, 60.0));
            v
        }
        WeatherKind::Cloudy => cloud(48.0, 48.0),
        WeatherKind::Fog => ink(&[-20.0f32, 0.0, 20.0].map(|dy| Shape::Rect {
            x: 20.0,
            y: 45.0 + dy,
            w: 56.0,
            h: 6.0,
            rad: 0.0,
        })),
        WeatherKind::Rain => rain(),
        WeatherKind::Snow => {
            let mut v = cloud(48.0, 40.0);
            v.extend(ink(&[-20.0f32, 0.0, 20.0].map(|dx| Shape::Disc {
                c: P(48.0 + dx, 72.0),
                r: 4.0,
            })));
            v
        }
        WeatherKind::Thunder => {
            let mut v = cloud(48.0, 40.0);
            v.extend(ink(&[
                Shape::Tri {
                    a: P(56.0, 60.0),
                    b: P(40.0, 73.0),
                    c: P(50.0, 73.0),
                },
                Shape::Tri {
                    a: P(46.0, 73.0),
                    b: P(56.0, 73.0),
                    c: P(40.0, 86.0),
                },
            ]));
            v
        }
    }
}

fn sun() -> Vec<Prim> {
    let c = (48.0, 48.0);
    let mut v = ink(&[Shape::Disc {
        c: P(c.0, c.1),
        r: 22.0,
    }]);
    for (x, y) in RAYS {
        let a = (c.0 + x * 30.0, c.1 + y * 30.0);
        let b = (c.0 + x * 42.0, c.1 + y * 42.0);
        v.push((seg(a, b, 5.0), Ink::Main));
    }
    v
}

/// Three discs on a flat base, around `(x, y)`.
fn cloud(x: f32, y: f32) -> Vec<Prim> {
    ink(&[
        Shape::Disc {
            c: P(x - 20.0, y),
            r: 16.0,
        },
        Shape::Disc {
            c: P(x, y - 14.0),
            r: 20.0,
        },
        Shape::Disc {
            c: P(x + 20.0, y),
            r: 16.0,
        },
        Shape::Rect {
            x: x - 20.0,
            y,
            w: 40.0,
            h: 16.0,
            rad: 0.0,
        },
        Shape::Rect {
            x: x - 28.0,
            y: y + 14.0,
            w: 56.0,
            h: 2.0,
            rad: 0.0,
        },
    ])
}

fn rain() -> Vec<Prim> {
    let mut v = poly(&RAIN_OUTLINE, 8.0);
    v.push((seg((28.0, 62.0), (74.0, 62.0), 8.0), Ink::Main));
    for (a, b) in [
        ((36.0, 74.0), (31.0, 90.0)),
        ((54.0, 74.0), (49.0, 90.0)),
        ((72.0, 74.0), (67.0, 90.0)),
    ] {
        v.push((seg(a, b, 8.0), Ink::Main));
    }
    v
}
