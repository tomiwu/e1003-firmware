//! When the firmware must power or wake the IT8951 before a refresh (issue 135).
//!
//! [`panel_start`] is pure. The firmware keeps whether the controller is started.

#[cfg(test)]
mod tests;

use crate::refresh_policy::RefreshPlan;

/// How to bring the controller up before the refresh steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelStart {
    /// The plan has no steps. Do not touch the panel.
    Skip,
    /// Power on, reset and init.
    Cold,
    /// The controller slept after the last refresh. Send `SYS_RUN` only.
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
