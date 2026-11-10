//! Firmware entry point. Issue 018: boot, bring up the display, show the grey bars.
//! Issue 019: start Wi-Fi with the credentials from NVS; offline mode when that fails.
//! Issue 020: read the RTC at boot; after Wi-Fi, SNTP sets the RTC.
#![forbid(unsafe_code)]

mod banner;
mod boot_log;
mod bsp;
mod display;
mod rtc;
mod wifi;
mod wifi_config;

use e1003_core::clock::{self, DateTime};
use e1003_core::status::{StatusInput, status_icons, wifi_bars};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::EspDefaultNvsPartition;

fn main() {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    let boot = std::time::Instant::now();
    log::info!(
        "{}",
        banner::boot_line(
            env!("CARGO_PKG_VERSION"),
            it8951_driver::PANEL_WIDTH,
            it8951_driver::PANEL_HEIGHT
        )
    );
    let p = match Peripherals::take() {
        Ok(p) => p,
        Err(e) => {
            log::error!("peripherals: {e}");
            return;
        }
    };
    let pins = p.pins;
    let mut rtc = rtc::Rtc::new(p.i2c0, pins.gpio19, pins.gpio20)
        .inspect_err(|e| log::error!("i2c: {e}"))
        .ok();
    let boot_time = rtc.as_mut().map(rtc::Rtc::read);
    match &boot_time {
        Some(Ok(utc)) => log::info!("rtc local {}", stamp(clock::to_local(*utc))),
        Some(Err(e)) => log::warn!("rtc: {e}"),
        None => {}
    }
    let cache_ok = matches!(boot_time, Some(Ok(_)));
    log::info!("cache usable: {cache_ok}");
    let display_pins = display::DisplayPins {
        sclk: pins.gpio7,
        miso: pins.gpio8,
        mosi: pins.gpio9,
        cs: pins.gpio10,
        panel_en: pins.gpio11,
        rst: pins.gpio12,
        hrdy: pins.gpio13,
        ite_en: pins.gpio21,
    };
    if let Err(e) = display::bring_up(boot, p.spi2, display_pins) {
        log::error!("display bring-up failed: {e}");
    }
    let (outcome, _wifi) = match (EspSystemEventLoop::take(), EspDefaultNvsPartition::take()) {
        (Ok(sysloop), Ok(nvs)) => wifi::connect(p.modem, sysloop, nvs),
        _ => (wifi_config::Outcome::Failed, None),
    };
    log::info!("{outcome}");
    let icons = status_icons(StatusInput {
        offline: outcome.offline(),
        ..StatusInput::default()
    });
    let bars = outcome.rssi().map_or(0, wifi_bars);
    log::info!("status: offline {}, wifi bars {bars}", icons.offline);
    if !outcome.offline() {
        sync_clock(rtc.as_mut());
    }
}

/// SNTP time into the RTC.
fn sync_clock(rtc: Option<&mut rtc::Rtc>) {
    let Some(utc) = rtc::sntp_now(std::time::Duration::from_secs(bsp::SNTP_TIMEOUT_S)) else {
        log::warn!("sntp: no sync");
        return;
    };
    log::info!("sntp local {}", stamp(clock::to_local(utc)));
    if let Some(Err(e)) = rtc.map(|r| r.write(utc)) {
        log::error!("rtc write: {e}");
    }
}

/// `YYYY-MM-DD HH:MM:SS`.
fn stamp(t: DateTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.date.year, t.date.month, t.date.day, t.time.hour, t.time.minute, t.second
    )
}
