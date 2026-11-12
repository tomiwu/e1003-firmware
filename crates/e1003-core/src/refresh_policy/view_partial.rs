//! Partial refresh steps for a view change (issue 212): one area per block, GC16 (`ESPHome` index 2).

use alloc::vec::Vec;

use super::{RefreshMode, Step};
use crate::framebuffer::Area;

/// Plans partial steps for [`super::RefreshReason::ViewChange`] (`ESPHome`: one window per block).
#[must_use]
pub fn view_change_steps(damage: &[Area]) -> Vec<Step> {
    damage
        .iter()
        .map(|&area| Step {
            area,
            mode: RefreshMode::Gc16,
        })
        .collect()
}
