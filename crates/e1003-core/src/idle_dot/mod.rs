#[cfg(test)]
mod tests;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::framebuffer::FrameBuffer;
use crate::icons;
use crate::layout as l;

/// True while the screen reacts to touch: `touch_ready` and less than `idle_ms` since the last
/// input. Without an input since boot, `last_input_ms` is the boot time (0).
#[must_use]
pub fn dot_on(touch_ready: bool, last_input_ms: u64, now_ms: u64, idle_ms: u64) -> bool {
    touch_ready && now_ms.saturating_sub(last_input_ms) < idle_ms
}

/// Touch is ready while the last read of the touch controller was good. At boot it is not
/// ready: no read was done yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TouchReady {
    ready: bool,
}

impl TouchReady {
    /// Records one read of the controller (`ok`: the read was good). Returns the new state
    /// when it changes, so that the caller can log it and redraw the dot.
    pub fn read(&mut self, ok: bool) -> Option<bool> {
        let changed = self.ready != ok;
        self.ready = ok;
        changed.then_some(ok)
    }

    /// True after a good read and before the next read error.
    #[must_use]
    pub fn is_ready(self) -> bool {
        self.ready
    }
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
