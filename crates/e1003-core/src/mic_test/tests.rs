use super::*;
use crate::framebuffer::{FrameBuffer, HEIGHT, WIDTH};

#[test]
fn button_pins_match_hardware() {
    assert_eq!((BUTTON_REFRESH, BUTTON_RIGHT, BUTTON_LEFT), (3, 4, 5));
}

#[test]
fn state_texts_match_the_issue() {
    assert_eq!(TEXT_PROMPT, "MIC TEST - press RIGHT button (5 s)");
    assert_eq!(TEXT_RECORDING, "RECORDING 5 s...");
    assert_eq!(TEXT_SLEEPING, "MIC TEST - sleeping");
}

#[test]
fn bar_px_scales_with_level() {
    let full = 1600 - 4 * 4 - 2 * 4;
    assert_eq!(bar_px(0, full), 0);
    assert!(bar_px(4000, full) > bar_px(400, full));
    assert_eq!(bar_px(32768, full), full);
}

#[test]
fn recording_band_fits_inside_the_panel() {
    assert!(RECORD_BAND.x + RECORD_BAND.w <= i32::from(WIDTH));
    assert!(RECORD_BAND.y + RECORD_BAND.h <= i32::from(HEIGHT));
}

#[test]
fn prompt_screen_draws_black_text() {
    use embedded_graphics_core::pixelcolor::Gray4;
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Screen::Prompt);
    let has_ink = (0..WIDTH).any(|x| (0..HEIGHT).any(|y| fb.pixel(x, y) == Some(Gray4::BLACK)));
    assert!(has_ink);
}
