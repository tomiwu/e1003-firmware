//! Wake cause, kept counters and deep sleep (issue 022). Decisions are in core `power`.
//!
//! Wake sources: timer every 30 min and EXT1 on GPIO4 (white button, low when pressed).
//! esp-idf-hal has no safe EXT1 "any low" mode; with one pin, "all low" is the same.
//! GPIO3 as a second wake pin needs "any low" (see docs/power.md).

use std::time::Duration;

use e1003_core::power::{self, STATE_BYTES, Wake};
use e1003_core::refresh_policy::RefreshCounters;
use esp_idf_svc::hal::gpio::{Gpio4, PinDriver, Pull, RtcInput};
use esp_idf_svc::hal::reset::WakeupReason;
use esp_idf_svc::hal::sleep::{DeepSleep, RtcWakeLevel};
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::EspError;

/// NVS namespace and key of the kept counters.
const KEPT_NAMESPACE: &str = "kept";
const KEPT_KEY: &str = "counters";

/// Why the chip started.
#[must_use]
pub fn wake_cause() -> Wake {
    match WakeupReason::get() {
        WakeupReason::Unknown => Wake::PowerOn,
        WakeupReason::Timer => Wake::Timer,
        WakeupReason::Button => Wake::Button,
        WakeupReason::ULP | WakeupReason::Other(_) => Wake::Other,
    }
}

/// The counters kept over deep sleep. Cold-boot counters when there are none.
///
/// The counters are in NVS, not in RTC memory: RTC memory statics need `unsafe`
/// (`link_section`), which the firmware forbids. About 50 small writes a day.
#[must_use]
pub fn load_counters(nvs: &EspDefaultNvsPartition) -> RefreshCounters {
    let Ok(store) = EspNvs::<NvsDefault>::new(nvs.clone(), KEPT_NAMESPACE, true) else {
        return RefreshCounters::default();
    };
    let mut buf = [0u8; STATE_BYTES];
    match store.get_blob(KEPT_KEY, &mut buf) {
        Ok(Some(bytes)) => power::decode_state(bytes),
        _ => RefreshCounters::default(),
    }
}

/// Saves the counters for the next wake.
///
/// # Errors
/// NVS error.
pub fn save_counters(nvs: &EspDefaultNvsPartition, c: &RefreshCounters) -> Result<(), EspError> {
    let store = EspNvs::<NvsDefault>::new(nvs.clone(), KEPT_NAMESPACE, true)?;
    store.set_blob(KEPT_KEY, &power::encode_state(c))
}

/// The GPIO4 button as an RTC input with pull-up. The idle loop reads it, and deep sleep wakes
/// on it.
pub type HomeButton = PinDriver<'static, RtcInput>;

/// Sets up the GPIO4 button.
///
/// # Errors
/// Pin setup error.
pub fn home_button(button: Gpio4<'static>) -> Result<HomeButton, EspError> {
    PinDriver::rtc_input(button, Pull::Up)
}

/// Deep sleep until the timer or the GPIO4 button. Returns only when the setup fails.
///
/// # Errors
/// Sleep setup error.
pub fn deep_sleep(pin: &HomeButton) -> Result<(), EspError> {
    log::info!("deep sleep for {} s or GPIO4", power::WAKE_EVERY_S);
    DeepSleep::new()?
        .wakeup_on_timer(Duration::from_secs(power::WAKE_EVERY_S))?
        .wakeup_on_rtc(pin, RtcWakeLevel::AllLow)?
        .enter()
}
