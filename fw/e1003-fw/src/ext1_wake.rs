//! EXT1 deep-sleep wake status (PRD voice-ask VA-D2).

use e1003_core::power::{self, Ext1WakeReason, Wake};

use esp_idf_svc::hal::reset::WakeupReason;

#[allow(unsafe_code)] // VA-D2: esp-idf-hal has no safe `esp_sleep_get_ext1_wakeup_status`.
fn ext1_wakeup_mask() -> u32 {
    let raw = unsafe { esp_idf_svc::sys::esp_sleep_get_ext1_wakeup_status() };
    u32::try_from(raw).unwrap_or(u32::MAX)
}

#[must_use]
pub fn ext1_wake_reason() -> Ext1WakeReason {
    power::ext1_wake_reason(ext1_wakeup_mask())
}

/// The `wake: …` line when this boot is an EXT1 GPIO4 ask wake.
#[must_use]
pub fn wake_detail_line(wake: Wake) -> Option<&'static str> {
    if !matches!(WakeupReason::get(), WakeupReason::Button) || wake != Wake::Button {
        return None;
    }
    power::ext1_wake_log_line(ext1_wake_reason())
}
