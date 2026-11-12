//! `ESPHome`-style window alignment before an area load (issue 212).
use crate::{Area, AreaError, PANEL_WIDTH};

/// A rectangle before alignment (pixel coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRect {
    /// Left edge in pixels.
    pub x: u16,
    /// Top edge in pixels.
    pub y: u16,
    /// Width in pixels.
    pub w: u16,
    /// Height in pixels.
    pub h: u16,
}

impl WindowRect {
    /// Builds a window rectangle.
    #[must_use]
    pub const fn new(x: u16, y: u16, w: u16, h: u16) -> Self {
        Self { x, y, w, h }
    }
}

/// Aligns `x` and `w` like `ESPHome` `window.h`: `x` rounds down to 4 px, `x + w` rounds up to
/// 4 px, then the window clips to the panel. `y` and `h` stay the same.
#[must_use]
pub fn align_window(x: u16, y: u16, w: u16, h: u16) -> (u16, u16, u16, u16) {
    let x_aligned = x - x % 4;
    let right = u32::from(x) + u32::from(w);
    let right_aligned = right.div_ceil(4) * 4;
    let mut w_aligned = right_aligned.saturating_sub(u32::from(x_aligned));
    let panel = u32::from(PANEL_WIDTH);
    if u32::from(x_aligned) + w_aligned > panel {
        w_aligned = panel.saturating_sub(u32::from(x_aligned));
    }
    (
        x_aligned,
        y,
        u16::try_from(w_aligned).unwrap_or(PANEL_WIDTH),
        h,
    )
}

/// Aligns then builds a driver [`Area`].
///
/// # Errors
/// [`AreaError`] when the aligned window is empty or past the panel edge.
pub fn aligned_area(x: u16, y: u16, w: u16, h: u16) -> Result<Area, AreaError> {
    let (x, y, w, h) = align_window(x, y, w, h);
    Area::new(x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PANEL_HEIGHT;

    #[test]
    fn esphome_example_rounds_x_down_and_w_up() {
        assert_eq!(align_window(1342, 10, 95, 20), (1340, 10, 100, 20));
    }

    #[test]
    fn mirror_x_after_align_matches_esphome() {
        let (x, y, w, h) = align_window(1342, 10, 95, 20);
        let area = Area::new(x, y, w, h).unwrap();
        assert_eq!(area.mirror_x().x, 432);
        assert_eq!(
            (area.mirror_x().y, area.mirror_x().w, area.mirror_x().h),
            (y, w, h)
        );
    }

    #[test]
    fn aligned_y_and_h_are_unchanged() {
        assert_eq!(align_window(7, 99, 10, 55).1, 99);
        assert_eq!(align_window(7, 99, 10, 55).3, 55);
    }

    #[test]
    fn clip_to_panel_width() {
        let (x, _, w, _) = align_window(PANEL_WIDTH - 2, 0, 4, 1);
        assert_eq!(x + w, PANEL_WIDTH);
    }

    #[test]
    fn aligned_area_rejects_zero_height() {
        assert_eq!(aligned_area(0, 0, 4, 0), Err(AreaError::Empty));
    }

    #[test]
    fn full_width_row_is_valid() {
        let area = aligned_area(0, 0, PANEL_WIDTH, PANEL_HEIGHT).unwrap();
        assert_eq!(area.w, PANEL_WIDTH);
    }
}
