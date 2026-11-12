//! Clothing pictures for the dress view (calendar #84 subset, drawn with primitives).

use alloc::vec::Vec;

use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use embedded_graphics_core::primitives::Rectangle;

use crate::contract::DressIcon;
use crate::icons::P;

use super::shape_sets::{self, Prim};

const G: u16 = 96;

fn scale(width_px: u16) -> f32 {
    f32::from(G) / f32::from(width_px.max(1))
}

fn paint<D>(
    target: &mut D,
    origin: Point,
    width_px: u16,
    colour: Gray4,
    prims: &[Prim],
) -> Result<Rectangle, D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let s = scale(width_px);
    let edge = i32::try_from(u32::from(width_px)).unwrap_or(0);
    let bounds = Rectangle::new(
        origin,
        Size::new(
            u32::try_from(edge.max(0)).unwrap_or(0),
            u32::try_from(edge.max(0)).unwrap_or(0),
        ),
    );
    let pixels = (0..edge)
        .flat_map(|y| (0..edge).map(move |x| Point::new(x, y)))
        .filter_map(|local| {
            #[allow(clippy::cast_precision_loss)]
            let p = P(local.x as f32 * s, local.y as f32 * s);
            prims.iter().rev().find(|shape| shape.contains(p))?;
            Some(Pixel(origin + local, colour))
        })
        .collect::<Vec<_>>();
    target.draw_iter(pixels)?;
    Ok(bounds)
}

/// Draws one clothing icon. `take` selects black ink; otherwise muted grey.
///
/// # Errors
/// The error of the draw target.
pub fn draw_icon<D>(
    target: &mut D,
    icon: DressIcon,
    origin: Point,
    width_px: u16,
    take: bool,
) -> Result<Rectangle, D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let colour = if take { Gray4::BLACK } else { Gray4::new(5) };
    paint(
        target,
        origin,
        width_px,
        colour,
        &shape_sets::for_icon(icon),
    )
}
