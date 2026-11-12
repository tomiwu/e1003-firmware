//! Primitive sets for each dress icon.

use alloc::vec;
use alloc::vec::Vec;

use crate::contract::DressIcon;
use crate::icons::{P, Shape};

pub(super) type Prim = Shape;

#[must_use]
pub(super) fn for_icon(icon: DressIcon) -> Vec<Prim> {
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

fn jacket() -> Vec<Prim> {
    vec![
        Shape::Rect {
            x: 24.0,
            y: 38.0,
            w: 48.0,
            h: 40.0,
            rad: 8.0,
        },
        Shape::Rect {
            x: 40.0,
            y: 18.0,
            w: 16.0,
            h: 24.0,
            rad: 4.0,
        },
    ]
}

fn hat() -> Vec<Prim> {
    vec![
        Shape::Rect {
            x: 20.0,
            y: 52.0,
            w: 56.0,
            h: 8.0,
            rad: 2.0,
        },
        Shape::Disc {
            c: P(48.0, 40.0),
            r: 22.0,
        },
    ]
}

fn gloves() -> Vec<Prim> {
    vec![
        Shape::Rect {
            x: 20.0,
            y: 30.0,
            w: 20.0,
            h: 44.0,
            rad: 8.0,
        },
        Shape::Rect {
            x: 56.0,
            y: 30.0,
            w: 20.0,
            h: 44.0,
            rad: 8.0,
        },
    ]
}

fn umbrella() -> Vec<Prim> {
    vec![
        Shape::Half {
            c: P(48.0, 50.0),
            r: 28.0,
            w: 6.0,
            dir: P(0.0, -1.0),
        },
        Shape::Seg {
            a: P(48.0, 50.0),
            b: P(48.0, 78.0),
            w: 4.0,
        },
    ]
}

fn raincoat() -> Vec<Prim> {
    vec![Shape::Rect {
        x: 18.0,
        y: 18.0,
        w: 60.0,
        h: 62.0,
        rad: 10.0,
    }]
}

fn scarf() -> Vec<Prim> {
    vec![
        Shape::Rect {
            x: 18.0,
            y: 44.0,
            w: 60.0,
            h: 12.0,
            rad: 4.0,
        },
        Shape::Rect {
            x: 54.0,
            y: 56.0,
            w: 18.0,
            h: 26.0,
            rad: 4.0,
        },
    ]
}

fn boots() -> Vec<Prim> {
    vec![
        Shape::Rect {
            x: 18.0,
            y: 40.0,
            w: 22.0,
            h: 36.0,
            rad: 4.0,
        },
        Shape::Rect {
            x: 56.0,
            y: 40.0,
            w: 22.0,
            h: 36.0,
            rad: 4.0,
        },
    ]
}

fn sunglasses() -> Vec<Prim> {
    vec![
        Shape::Frame {
            x: 22.0,
            y: 42.0,
            w: 22.0,
            h: 14.0,
            rad: 4.0,
            lw: 4.0,
        },
        Shape::Frame {
            x: 52.0,
            y: 42.0,
            w: 22.0,
            h: 14.0,
            rad: 4.0,
            lw: 4.0,
        },
        Shape::Seg {
            a: P(44.0, 49.0),
            b: P(52.0, 49.0),
            w: 3.0,
        },
    ]
}

fn layer() -> Vec<Prim> {
    vec![
        Shape::Rect {
            x: 24.0,
            y: 24.0,
            w: 48.0,
            h: 28.0,
            rad: 6.0,
        },
        Shape::Rect {
            x: 20.0,
            y: 50.0,
            w: 56.0,
            h: 28.0,
            rad: 6.0,
        },
    ]
}

fn shorts() -> Vec<Prim> {
    vec![Shape::Tri {
        a: P(28.0, 32.0),
        b: P(68.0, 32.0),
        c: P(48.0, 78.0),
    }]
}

fn tshirt() -> Vec<Prim> {
    vec![
        Shape::Rect {
            x: 32.0,
            y: 50.0,
            w: 32.0,
            h: 30.0,
            rad: 4.0,
        },
        Shape::Rect {
            x: 20.0,
            y: 36.0,
            w: 56.0,
            h: 16.0,
            rad: 4.0,
        },
    ]
}

fn backpack() -> Vec<Prim> {
    vec![
        Shape::Rect {
            x: 30.0,
            y: 28.0,
            w: 36.0,
            h: 50.0,
            rad: 8.0,
        },
        Shape::Seg {
            a: P(48.0, 16.0),
            b: P(48.0, 28.0),
            w: 4.0,
        },
    ]
}
