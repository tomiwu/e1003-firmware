//! Primitive sets for each dress icon. Shapes must read as clothes at card size (#213).

use alloc::vec;
use alloc::vec::Vec;

use crate::contract::DressIcon;
use crate::icons::{P, Shape};

#[must_use]
pub(super) fn for_icon(icon: DressIcon) -> Vec<Shape> {
    match icon {
        DressIcon::Jacket => jacket(),
        DressIcon::Hat => hat(),
        DressIcon::Gloves => gloves(),
        DressIcon::Umbrella => umbrella(),
        DressIcon::Raincoat => raincoat(),
        DressIcon::Scarf => scarf(),
        DressIcon::Boots => boots(),
        DressIcon::Sunglasses => sunglasses(),
        DressIcon::Layer => layer(),
        DressIcon::Shorts => shorts(),
        DressIcon::Tshirt => tshirt(),
        DressIcon::Backpack => backpack(),
    }
}

fn jacket() -> Vec<Shape> {
    vec![
        // Left sleeve.
        Shape::Rect {
            x: 10.0,
            y: 28.0,
            w: 18.0,
            h: 36.0,
            rad: 6.0,
        },
        // Right sleeve.
        Shape::Rect {
            x: 68.0,
            y: 28.0,
            w: 18.0,
            h: 36.0,
            rad: 6.0,
        },
        // Body.
        Shape::Rect {
            x: 24.0,
            y: 30.0,
            w: 48.0,
            h: 52.0,
            rad: 6.0,
        },
        // Collar left.
        Shape::Tri {
            a: P(34.0, 22.0),
            b: P(48.0, 38.0),
            c: P(28.0, 38.0),
        },
        // Collar right.
        Shape::Tri {
            a: P(62.0, 22.0),
            b: P(68.0, 38.0),
            c: P(48.0, 38.0),
        },
    ]
}

fn hat() -> Vec<Shape> {
    vec![
        Shape::Disc {
            c: P(48.0, 42.0),
            r: 24.0,
        },
        Shape::Rect {
            x: 14.0,
            y: 56.0,
            w: 68.0,
            h: 10.0,
            rad: 4.0,
        },
        Shape::Rect {
            x: 36.0,
            y: 18.0,
            w: 24.0,
            h: 14.0,
            rad: 4.0,
        },
    ]
}

fn gloves() -> Vec<Shape> {
    // One mitten with a clear thumb so it never reads as quote marks.
    vec![
        // Palm.
        Shape::Rect {
            x: 28.0,
            y: 34.0,
            w: 36.0,
            h: 42.0,
            rad: 14.0,
        },
        // Fingers top.
        Shape::Rect {
            x: 30.0,
            y: 18.0,
            w: 32.0,
            h: 22.0,
            rad: 10.0,
        },
        // Thumb.
        Shape::Disc {
            c: P(22.0, 52.0),
            r: 12.0,
        },
        Shape::Rect {
            x: 14.0,
            y: 48.0,
            w: 16.0,
            h: 18.0,
            rad: 8.0,
        },
    ]
}

fn umbrella() -> Vec<Shape> {
    vec![
        Shape::Half {
            c: P(48.0, 48.0),
            r: 32.0,
            w: 8.0,
            dir: P(0.0, -1.0),
        },
        Shape::Disc {
            c: P(48.0, 20.0),
            r: 6.0,
        },
        Shape::Seg {
            a: P(48.0, 48.0),
            b: P(48.0, 78.0),
            w: 5.0,
        },
        Shape::Seg {
            a: P(48.0, 78.0),
            b: P(58.0, 84.0),
            w: 5.0,
        },
    ]
}

fn raincoat() -> Vec<Shape> {
    vec![
        // Hood.
        Shape::Disc {
            c: P(48.0, 28.0),
            r: 20.0,
        },
        // Body.
        Shape::Rect {
            x: 20.0,
            y: 34.0,
            w: 56.0,
            h: 50.0,
            rad: 8.0,
        },
        // Belt.
        Shape::Rect {
            x: 18.0,
            y: 54.0,
            w: 60.0,
            h: 8.0,
            rad: 2.0,
        },
    ]
}

fn scarf() -> Vec<Shape> {
    // Neck loop with two hanging ends — not an L / ¬ glyph.
    vec![
        Shape::Ring {
            c: P(48.0, 34.0),
            r: 18.0,
            w: 10.0,
        },
        Shape::Rect {
            x: 34.0,
            y: 48.0,
            w: 12.0,
            h: 34.0,
            rad: 4.0,
        },
        Shape::Rect {
            x: 50.0,
            y: 48.0,
            w: 12.0,
            h: 28.0,
            rad: 4.0,
        },
        // Fringe tips.
        Shape::Seg {
            a: P(36.0, 80.0),
            b: P(36.0, 88.0),
            w: 3.0,
        },
        Shape::Seg {
            a: P(44.0, 80.0),
            b: P(44.0, 88.0),
            w: 3.0,
        },
        Shape::Seg {
            a: P(52.0, 74.0),
            b: P(52.0, 84.0),
            w: 3.0,
        },
        Shape::Seg {
            a: P(60.0, 74.0),
            b: P(60.0, 84.0),
            w: 3.0,
        },
    ]
}

fn boots() -> Vec<Shape> {
    vec![
        // Left shaft.
        Shape::Rect {
            x: 16.0,
            y: 22.0,
            w: 24.0,
            h: 42.0,
            rad: 4.0,
        },
        // Left foot.
        Shape::Rect {
            x: 16.0,
            y: 58.0,
            w: 36.0,
            h: 18.0,
            rad: 6.0,
        },
        // Right shaft.
        Shape::Rect {
            x: 56.0,
            y: 22.0,
            w: 24.0,
            h: 42.0,
            rad: 4.0,
        },
        // Right foot.
        Shape::Rect {
            x: 44.0,
            y: 58.0,
            w: 36.0,
            h: 18.0,
            rad: 6.0,
        },
    ]
}

fn sunglasses() -> Vec<Shape> {
    vec![
        Shape::Frame {
            x: 14.0,
            y: 38.0,
            w: 28.0,
            h: 20.0,
            rad: 6.0,
            lw: 5.0,
        },
        Shape::Frame {
            x: 54.0,
            y: 38.0,
            w: 28.0,
            h: 20.0,
            rad: 6.0,
            lw: 5.0,
        },
        Shape::Seg {
            a: P(42.0, 48.0),
            b: P(54.0, 48.0),
            w: 4.0,
        },
        // Temples.
        Shape::Seg {
            a: P(14.0, 44.0),
            b: P(4.0, 40.0),
            w: 3.0,
        },
        Shape::Seg {
            a: P(82.0, 44.0),
            b: P(92.0, 40.0),
            w: 3.0,
        },
    ]
}

fn layer() -> Vec<Shape> {
    vec![
        // Back layer (wider).
        Shape::Rect {
            x: 18.0,
            y: 28.0,
            w: 60.0,
            h: 48.0,
            rad: 6.0,
        },
        // Front layer (offset).
        Shape::Rect {
            x: 28.0,
            y: 38.0,
            w: 48.0,
            h: 42.0,
            rad: 6.0,
        },
        // Neck of front.
        Shape::Rect {
            x: 40.0,
            y: 28.0,
            w: 24.0,
            h: 14.0,
            rad: 4.0,
        },
    ]
}

fn shorts() -> Vec<Shape> {
    vec![
        // Waistband.
        Shape::Rect {
            x: 22.0,
            y: 24.0,
            w: 52.0,
            h: 12.0,
            rad: 3.0,
        },
        // Left leg.
        Shape::Rect {
            x: 22.0,
            y: 34.0,
            w: 22.0,
            h: 40.0,
            rad: 6.0,
        },
        // Right leg.
        Shape::Rect {
            x: 52.0,
            y: 34.0,
            w: 22.0,
            h: 40.0,
            rad: 6.0,
        },
    ]
}

fn tshirt() -> Vec<Shape> {
    vec![
        // Body.
        Shape::Rect {
            x: 28.0,
            y: 36.0,
            w: 40.0,
            h: 44.0,
            rad: 4.0,
        },
        // Left sleeve.
        Shape::Rect {
            x: 10.0,
            y: 30.0,
            w: 22.0,
            h: 18.0,
            rad: 6.0,
        },
        // Right sleeve.
        Shape::Rect {
            x: 64.0,
            y: 30.0,
            w: 22.0,
            h: 18.0,
            rad: 6.0,
        },
        // Shoulders / neck yoke.
        Shape::Rect {
            x: 22.0,
            y: 26.0,
            w: 52.0,
            h: 16.0,
            rad: 4.0,
        },
    ]
}

fn backpack() -> Vec<Shape> {
    vec![
        // Body.
        Shape::Rect {
            x: 26.0,
            y: 28.0,
            w: 44.0,
            h: 54.0,
            rad: 8.0,
        },
        // Top pocket.
        Shape::Rect {
            x: 32.0,
            y: 34.0,
            w: 32.0,
            h: 16.0,
            rad: 4.0,
        },
        // Left strap.
        Shape::Seg {
            a: P(32.0, 30.0),
            b: P(22.0, 78.0),
            w: 5.0,
        },
        // Right strap.
        Shape::Seg {
            a: P(64.0, 30.0),
            b: P(74.0, 78.0),
            w: 5.0,
        },
        // Handle.
        Shape::Seg {
            a: P(40.0, 18.0),
            b: P(56.0, 18.0),
            w: 5.0,
        },
    ]
}
