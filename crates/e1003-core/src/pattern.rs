//! Test patterns for the panel bring-up and the hardware tests.
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::Gray4;
use embedded_graphics_core::primitives::Rectangle;

use crate::framebuffer::{FrameBuffer, HEIGHT, WIDTH};

/// Number of grey bars in the test pattern.
pub const BAR_COUNT: u16 = 16;

/// Draws 16 vertical grey bars: bar `n` (from the left) has level `n`, 0 = black.
pub fn grey_bars<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>) {
    let bar = WIDTH / BAR_COUNT;
    for level in 0..BAR_COUNT {
        let x = i32::from(level * bar);
        let rect = Rectangle::new(
            Point::new(x, 0),
            Size::new(u32::from(bar), u32::from(HEIGHT)),
        );
        let luma = u8::try_from(level).unwrap_or(15);
        let Ok(()) = fb.fill_solid(&rect, Gray4::new(luma));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grey_bars_have_16_levels_from_black_to_white() {
        let mut fb = FrameBuffer::new_boxed();
        grey_bars(&mut fb);
        for n in 0..16u8 {
            let x = u16::from(n) * 117;
            assert_eq!(fb.pixel(x, 0), Some(Gray4::new(n)));
            assert_eq!(fb.pixel(x + 116, 1403), Some(Gray4::new(n)));
        }
    }
}
