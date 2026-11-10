//! Test-pattern build (feature `test-pattern`) for the bring-up smoke test (#34).
//! Boot draws the grey bars with one GC16 refresh. No Wi-Fi and no HTTP.
use e1003_core::contract::Date;
use e1003_core::power;
use e1003_core::refresh_policy::{LocalTime, RefreshCounters, RefreshReason};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::Gpio4;
use esp_idf_svc::hal::spi::SPI2;

use crate::{display, elapsed_ms, sleep};

/// Log line that the smoke test looks for.
pub const DONE_LINE: &str = "test-pattern: done";

/// A fixed refresh input: first boot, so the plan is one full GC16 refresh.
fn input() -> display::RefreshInput {
    display::RefreshInput {
        counters: RefreshCounters::default(),
        reason: RefreshReason::Boot,
        now: LocalTime {
            date: Date {
                year: 2000,
                month: 1,
                day: 1,
            },
            hour: 0,
            minute: 0,
        },
        hash: 1,
    }
}

/// Draws the grey bars, idles, then deep-sleeps.
pub fn run(
    boot: std::time::Instant,
    spi2: SPI2<'static>,
    pins: display::DisplayPins,
    wake_pin: Gpio4<'static>,
) {
    let _power_off = match display::bring_up(boot, spi2, pins, &input(), None) {
        Ok((power_off, _)) => {
            log::info!("{DONE_LINE}");
            Some(power_off)
        }
        Err(e) => {
            log::error!("display bring-up failed: {e}");
            None
        }
    };
    while !power::sleep_due(0, elapsed_ms(boot)) {
        FreeRtos::delay_ms(1000);
    }
    // After #24, deep_sleep takes &HomeButton (RTC input), not the raw GPIO.
    let home = match sleep::home_button(wake_pin) {
        Ok(pin) => pin,
        Err(e) => {
            log::error!("home button: {e}");
            return;
        }
    };
    if let Err(e) = sleep::deep_sleep(&home) {
        log::error!("deep sleep: {e}");
    }
}
