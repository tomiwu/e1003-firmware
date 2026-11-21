#[cfg(test)]
mod tests;

use crate::refresh_policy::RefreshPlan;

/// How to bring the controller up before the refresh steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelStart {
    Skip,
    Cold,
    Wake,
}

/// Decides how the panel starts for `plan` when `controller_started` is the idle-loop state.
///
/// The firmware sets `controller_started` to false only after it cuts panel power for deep sleep.
#[must_use]
pub fn panel_start(plan: &RefreshPlan, controller_started: bool) -> PanelStart {
    if plan.steps.is_empty() {
        PanelStart::Skip
    } else if controller_started {
        PanelStart::Wake
    } else {
        PanelStart::Cold
    }
}
