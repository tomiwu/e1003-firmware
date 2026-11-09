//! Firmware entry point. Issue 001: boot, log one line, return.
#![forbid(unsafe_code)]

mod banner;

fn main() {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    log::info!(
        "{}",
        banner::boot_line(
            env!("CARGO_PKG_VERSION"),
            it8951_driver::PANEL_WIDTH,
            it8951_driver::PANEL_HEIGHT
        )
    );
}
