//! Home fixture build (feature `fixture-home`) for device photos (#145).
//! Boot paints invented data at a fixed local time. No Wi-Fi and no HTTP.
use e1003_core::clock::{self, DateTime};
use e1003_core::contract::{Date, Time, parse};
use e1003_core::home::{BootView, Home};
use e1003_core::power;
use e1003_core::refresh_policy::{LocalTime, RefreshCounters, RefreshReason};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::Gpio4;
use esp_idf_svc::hal::spi::SPI2;

use crate::{display, elapsed_ms, sleep};

/// Log line for the coordinator.
pub const DONE_LINE: &str = "fixture-home: done";

const FIXTURE_DAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};
const FIXTURE_TIME: Time = Time {
    hour: 10,
    minute: 30,
};

fn fixture_json() -> &'static [u8] {
    match option_env!("E1003_FIXTURE_NAME").unwrap_or("six-events") {
        "dense-day" => include_bytes!("../../../crates/e1003-sim/fixtures/dense-day.json"),
        "ten-events" => include_bytes!("../../../crates/e1003-sim/fixtures/ten-events.json"),
        "payment-due" => include_bytes!("../../../crates/e1003-sim/fixtures/payment-due.json"),
        "no-payment" => include_bytes!("../../../crates/e1003-sim/fixtures/no-payment.json"),
        "dress-hourly" => include_bytes!("../../../crates/e1003-sim/fixtures/dress-hourly.json"),
        _ => include_bytes!("../../../crates/e1003-sim/fixtures/six-events.json"),
    }
}

fn fixture_battery() -> u8 {
    option_env!("E1003_FIXTURE_BATTERY")
        .and_then(|s| s.parse().ok())
        .unwrap_or(80)
}

fn fixture_selected_day() -> Option<u8> {
    option_env!("E1003_FIXTURE_SELECTED_DAY").and_then(|s| s.parse().ok())
}

fn local_datetime() -> DateTime {
    let date = FIXTURE_DAY;
    let time = FIXTURE_TIME;
    // Europe/Warsaw is UTC+1 in March in the invented fixtures.
    DateTime {
        year: date.year,
        month: date.month,
        day: date.day,
        hour: time.hour.saturating_sub(1),
        minute: time.minute,
        second: 0,
    }
}

fn input(hash: u64) -> display::RefreshInput {
    display::RefreshInput {
        counters: RefreshCounters::default(),
        reason: RefreshReason::Boot,
        now: LocalTime {
            date: FIXTURE_DAY,
            hour: FIXTURE_TIME.hour,
            minute: FIXTURE_TIME.minute,
        },
        hash,
    }
}

/// Parses the fixture, paints the home screen, idles, then deep-sleeps.
pub fn run(
    boot: std::time::Instant,
    spi2: SPI2<'static>,
    pins: display::DisplayPins,
    wake_pin: Gpio4<'static>,
) {
    let data = parse(fixture_json()).inspect_err(|e| log::error!("fixture parse: {e:?}"));
    let Some(data) = data.ok() else {
        return;
    };
    let utc = local_datetime();
    let mut home = Home::at_boot(
        &data,
        &BootView {
            utc,
            last_good: clock::to_unix(utc),
            offline: true,
            dot: true,
            battery: Some(fixture_battery()),
        },
    );
    if let Some(day) = fixture_selected_day() {
        home.selected = Date {
            year: FIXTURE_DAY.year,
            month: FIXTURE_DAY.month,
            day,
        };
    }
    let log = home.weather_block_log();
    log::info!("weather block: {} ({} events)", log.mode.label(), log.timed);
    let hash = home.state_hash(e1003_core::status::fnv1a(fixture_json()));
    let mut panel = display::Panel::new(spi2, pins)
        .inspect_err(|e| log::error!("display pins: {e}"))
        .ok();
    let result = panel
        .as_mut()
        .map(|p| p.refresh(boot, &input(hash), &display::Content::home(&home)));
    match result {
        Some(Ok(_)) => log::info!("{DONE_LINE}"),
        Some(Err(e)) => log::error!("display failed: {e}"),
        None => {}
    }
    while !power::sleep_due(0, elapsed_ms(boot)) {
        FreeRtos::delay_ms(1000);
    }
    if let Some(Err(e)) = panel.as_mut().map(display::Panel::power_off) {
        log::warn!("panel power off: {e}");
    }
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
