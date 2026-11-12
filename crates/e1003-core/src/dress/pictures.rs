//! Clothing pictures for the dress view, drawn from the 1-bit icon atlas (#226).

use alloc::vec::Vec;

use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use embedded_graphics_core::primitives::Rectangle;

use crate::contract::DressIcon;

use super::atlas::{self, Bitmap};

/// Paints the ink cells of `bitmap`, scaled to a square of `width_px` pixels.
///
/// Paper cells are not touched, so the card fill shows through.
fn paint<D>(
    target: &mut D,
    origin: Point,
    width_px: u16,
    colour: Gray4,
    bitmap: &Bitmap,
) -> Result<Rectangle, D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    let side = u32::from(width_px);
    let bounds = Rectangle::new(origin, Size::new(side, side));
    let pixels = (0..width_px)
        .flat_map(|y| (0..width_px).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let (sx, sy) = atlas::source(x, y, width_px);
            bitmap.ink(sx, sy)
        })
        .map(|(x, y)| Pixel(origin + Point::new(i32::from(x), i32::from(y)), colour))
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
    paint(target, origin, width_px, colour, atlas::for_icon(icon))
}

/// Draws the fixed clothes mark (a hanger) of the header in black.
///
/// # Errors
/// The error of the draw target.
pub(super) fn draw_clothes_mark<D>(
    target: &mut D,
    origin: Point,
    width_px: u16,
) -> Result<Rectangle, D::Error>
where
    D: DrawTarget<Color = Gray4>,
{
    paint(target, origin, width_px, Gray4::BLACK, &atlas::HANGER)
}
