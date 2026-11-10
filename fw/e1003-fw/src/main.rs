//! Firmware entry point. Issue 018: boot, bring up the display, show the grey bars.
#![forbid(unsafe_code)]

mod banner;
mod boot_log;
mod bsp;
mod display;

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
    if let Err(e) = display::bring_up(boot) {
        log::error!("display bring-up failed: {e}");
    }
}
