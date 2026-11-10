//! The activity dot (UI spec v6.0, section 6.15): a black disc of 14 px at (8, 8) while the
//! device is awake. It goes away when the idle time ends and the device sleeps.
//!
//! The dot is not in the app state hash (`status::state_hash`): it changes only its own small
//! area (DU refresh), never the full screen.

#[cfg(test)]
mod tests;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::framebuffer::FrameBuffer;
use crate::icons;
use crate::layout as l;

/// True while the device is awake: less than `idle_ms` since the last input. Without an input
/// since boot, `last_input_ms` is the boot time (0), because the device is awake from boot.
#[must_use]
pub fn dot_on(last_input_ms: u64, now_ms: u64, idle_ms: u64) -> bool {
    now_ms.saturating_sub(last_input_ms) < idle_ms
}

/// Draws the dot (on) or clears its square to white (off).
pub fn draw_dot<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, on: bool) {
    let r = l::ACTIVITY_DOT;
    let _ = fb.fill_solid(&r.rectangle(), Gray4::WHITE);
    if on {
        let (cx, cy) = r.centre();
        let d = u16::try_from(r.w).unwrap_or(0);
        let _ = icons::disc(fb, Point::new(cx, cy), d, Gray4::BLACK);
    }
}
