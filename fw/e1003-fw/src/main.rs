//! Firmware entry point. Issue 018: boot, bring up the display, show the grey bars.
//! Issue 019: start Wi-Fi with the credentials from NVS; offline mode when that fails.
#![forbid(unsafe_code)]

mod banner;
mod boot_log;
mod bsp;
mod display;
mod wifi;
mod wifi_config;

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
    if let Err(e) = display::bring_up(boot, p.spi2, p.pins) {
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
}
