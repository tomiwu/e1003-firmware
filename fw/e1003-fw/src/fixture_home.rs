use e1003_core::clock;
use e1003_core::contract::{DataSource, Date, parse};
use e1003_core::home::{BootView, Home};
use e1003_core::power;
use e1003_core::refresh_policy::{LocalTime, RefreshCounters, RefreshReason};
use e1003_core::status::is_low_battery;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::Gpio4;
use esp_idf_svc::hal::spi::SPI2;

use crate::boot_log;
use crate::fixture_home_time::{FIXTURE_DAY, FIXTURE_TIME, fixture_utc};
use crate::{display, elapsed_ms, sleep};

/// Log line for the coordinator.
pub const DONE_LINE: &str = "fixture-home: done";

/// This build reads no touch, so the corner dot stays off (#319).
const DOT: bool = false;

fn fixture_json() -> &'static [u8] {
    match option_env!("E1003_FIXTURE_NAME").unwrap_or("six-events") {
        "dense-day" => include_bytes!("../../../crates/e1003-sim/fixtures/dense-day.json"),
        "dense-titles" => include_bytes!("../../../crates/e1003-sim/fixtures/dense-titles.json"),
        "cancelled-events" => {
            include_bytes!("../../../crates/e1003-sim/fixtures/cancelled-events.json")
        }
        "two-all-day" => include_bytes!("../../../crates/e1003-sim/fixtures/two-all-day.json"),
        "exam-events" => include_bytes!("../../../crates/e1003-sim/fixtures/exam-events.json"),
        "ten-events" => include_bytes!("../../../crates/e1003-sim/fixtures/ten-events.json"),
        "payment-due" => include_bytes!("../../../crates/e1003-sim/fixtures/payment-due.json"),
        "payment-test" => include_bytes!("../../../crates/e1003-sim/fixtures/payment-test.json"),
        "payment-overdue" => {
            include_bytes!("../../../crates/e1003-core/tests/fixtures/valid/payment-overdue.json")
        }
        "payment-pending" => {
            include_bytes!("../../../crates/e1003-core/tests/fixtures/valid/payment-pending.json")
        }
        "no-payment" => include_bytes!("../../../crates/e1003-sim/fixtures/no-payment.json"),
        "dress-hourly" => include_bytes!("../../../crates/e1003-sim/fixtures/dress-hourly.json"),
        "rotation-home" => include_bytes!("../../../crates/e1003-sim/fixtures/rotation-home.json"),
        "rotation-payment-due" => {
            include_bytes!("../../../crates/e1003-sim/fixtures/rotation-payment-due.json")
        }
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
    let utc = fixture_utc();
    let battery = fixture_battery();
    if is_low_battery(battery) {
        log::info!("{}", boot_log::battery_low(battery));
    }
    let mut home = Home::at_boot(
        &data,
        &BootView {
            utc,
            last_good: clock::to_unix(utc),
            offline: true,
            dot: DOT,
            battery: Some(battery),
        },
    );
    home.source = DataSource::Fixture;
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
    let wake_s = power::next_wake_s(input(hash).now, &data.info_slot_schedule);
    if let Err(e) = sleep::deep_sleep(&home, wake_s) {
        log::error!("deep sleep: {e}");
    }
}
