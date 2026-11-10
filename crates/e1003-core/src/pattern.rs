//! Test patterns for the panel bring-up and the hardware tests.
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::Gray4;
use embedded_graphics_core::primitives::Rectangle;

use crate::framebuffer::{FrameBuffer, HEIGHT, WIDTH};

/// Number of grey bars in the test pattern.
pub const BAR_COUNT: u16 = 16;

/// One-pixel black border on the test pattern edges.
const FRAME_PX: u16 = 1;

/// Draws 16 vertical grey bars: bar `n` (from the left) has level `n`, 0 = black.
pub fn grey_bars<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>) {
    let bar = WIDTH / BAR_COUNT;
    let inner_h = HEIGHT - 2 * FRAME_PX;
    let top = i32::from(FRAME_PX);
    for level in 0..BAR_COUNT {
        let x = i32::from(level * bar);
        let rect = Rectangle::new(
            Point::new(x, top),
            Size::new(u32::from(bar), u32::from(inner_h)),
        );
        let luma = u8::try_from(level).unwrap_or(15);
        let Ok(()) = fb.fill_solid(&rect, Gray4::new(luma));
    }
    let black = Gray4::new(0);
    let full_w = u32::from(WIDTH);
    let full_h = u32::from(HEIGHT);
    for rect in [
        Rectangle::new(Point::new(0, 0), Size::new(full_w, 1)),
        Rectangle::new(Point::new(0, i32::from(HEIGHT - 1)), Size::new(full_w, 1)),
        Rectangle::new(Point::new(0, 0), Size::new(1, full_h)),
        Rectangle::new(Point::new(i32::from(WIDTH - 1), 0), Size::new(1, full_h)),
    ] {
        let Ok(()) = fb.fill_solid(&rect, black);
    }
}

#[cfg(test)]
mod tests {
    use embedded_graphics_core::pixelcolor::GrayColor;

    use super::*;

    #[test]
    fn grey_bars_have_16_levels_from_black_to_white() {
        let mut fb = FrameBuffer::new_boxed();
        grey_bars(&mut fb);
        for n in 0..16u8 {
            let x = u16::from(n) * 117;
            assert_eq!(fb.pixel(x + 1, 1), Some(Gray4::new(n)));
            assert_eq!(fb.pixel(x + 115, 1402), Some(Gray4::new(n)));
        }
    }

    #[test]
    fn grey_bars_have_a_black_frame_on_all_four_edges() {
        let mut fb = FrameBuffer::new_boxed();
        grey_bars(&mut fb);
        let black = Some(Gray4::BLACK);
        for x in 0..WIDTH {
            assert_eq!(fb.pixel(x, 0), black, "top edge at x={x}");
            assert_eq!(fb.pixel(x, HEIGHT - 1), black, "bottom edge at x={x}");
        }
        for y in 0..HEIGHT {
            assert_eq!(fb.pixel(0, y), black, "left edge at y={y}");
            assert_eq!(fb.pixel(WIDTH - 1, y), black, "right edge at y={y}");
        }
    }

    #[test]
    fn grey_bars_keep_the_bar_level_inside_the_frame() {
        let mut fb = FrameBuffer::new_boxed();
        grey_bars(&mut fb);
        assert_eq!(fb.pixel(1, 1), Some(Gray4::new(0)));
        assert_eq!(fb.pixel(WIDTH - 2, 1), Some(Gray4::WHITE));
        assert_eq!(fb.pixel(WIDTH - 2, HEIGHT - 2), Some(Gray4::WHITE));
    }
}
