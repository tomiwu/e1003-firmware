//! Clothing pictures for the dress view, drawn from the 1-bit icon atlas (#226).

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use embedded_graphics_core::primitives::Rectangle;

use crate::contract::DressIcon;

use super::atlas::{self, Bitmap};

/// Paints the ink cells of `bitmap`, scaled to a square of `width_px` pixels.
///
/// Paper cells are not touched, so the card fill shows through. Each run of ink cells in an
/// atlas row is one filled block (issue 236): the pixels are those of [`atlas::source`].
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
    for (sy, row) in (0..atlas::SIDE).zip(bitmap.0.iter()) {
        let ys = cell_pixels(sy..sy + 1, width_px);
        let mut sx = 0;
        for run in row.as_bytes().chunk_by(|a, b| a == b) {
            let cells = sx..sx + u16::try_from(run.len()).unwrap_or(0);
            sx = cells.end;
            if run.first() == Some(&b'#') {
                let xs = cell_pixels(cells, width_px);
                let top_left = origin + Point::new(i32::from(xs.start), i32::from(ys.start));
                let block = Size::new(u32::from(xs.len_px()), u32::from(ys.len_px()));
                target.fill_solid(&Rectangle::new(top_left, block), colour)?;
            }
        }
    }
    Ok(Rectangle::new(origin, Size::new(side, side)))
}

/// A span of local pixels.
struct PixelSpan {
    start: u16,
    end: u16,
}

impl PixelSpan {
    fn len_px(&self) -> u16 {
        self.end.saturating_sub(self.start)
    }
}

/// The local pixels that [`atlas::source`] maps to the atlas cells `cells`.
///
/// Pixel `v` maps to the cell `v * SIDE / width_px`, so the first pixel of the cell `c` is
/// `c * width_px / SIDE`, rounded up.
fn cell_pixels(cells: core::ops::Range<u16>, width_px: u16) -> PixelSpan {
    let first = |cell: u16| {
        let px = (u32::from(cell) * u32::from(width_px)).div_ceil(u32::from(atlas::SIDE));
        u16::try_from(px).unwrap_or(width_px).min(width_px)
    };
    PixelSpan {
        start: first(cells.start),
        end: first(cells.end),
    }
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
