//! Mode-table timing build (feature `mode-table`) for waveform timing (#28, #34).
//! Pure helpers are host-tested with `rustc --test` (see `scripts/test-fw-host.sh`).

/// Log line that the device queue looks for.
pub const DONE_LINE: &str = "mode-table: done";

/// Panel width of the ED103TC2 (matches `it8951_driver::PANEL_WIDTH`).
pub const PANEL_W: u16 = 1872;
/// Panel height of the ED103TC2 (matches `it8951_driver::PANEL_HEIGHT`).
pub const PANEL_H: u16 = 1404;

/// Width of the partial timing rectangle.
pub const PARTIAL_W: u16 = 400;
/// Height of the partial timing rectangle.
pub const PARTIAL_H: u16 = 300;

/// One waveform mode with its LUT index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeSpec {
    /// Short mode name for the log line.
    pub name: &'static str,
    /// LUT mode number on the 10.3 inch panel.
    pub value: u16,
}

/// Modes in the order of the issue: INIT, DU, GC16, GL16, GLR16, GLD16, DU4, A2.
pub const MODES: &[ModeSpec] = &[
    ModeSpec {
        name: "INIT",
        value: 0,
    },
    ModeSpec {
        name: "DU",
        value: 1,
    },
    ModeSpec {
        name: "GC16",
        value: 2,
    },
    ModeSpec {
        name: "GL16",
        value: 3,
    },
    ModeSpec {
        name: "GLR16",
        value: 4,
    },
    ModeSpec {
        name: "GLD16",
        value: 5,
    },
    ModeSpec {
        name: "DU4",
        value: 7,
    },
    ModeSpec {
        name: "A2",
        value: 6,
    },
];

/// One refresh area of the mode table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaSpec {
    /// Short area name for the log line.
    pub name: &'static str,
    /// Left edge in panel pixels.
    pub x: u16,
    /// Top edge in panel pixels.
    pub y: u16,
    /// Width in panel pixels.
    pub w: u16,
    /// Height in panel pixels.
    pub h: u16,
}

/// Full panel and the 400×300 rectangle at the origin.
#[must_use]
pub fn areas(panel_w: u16, panel_h: u16) -> [AreaSpec; 2] {
    [
        AreaSpec {
            name: "full",
            x: 0,
            y: 0,
            w: panel_w,
            h: panel_h,
        },
        AreaSpec {
            name: "400x300",
            x: 0,
            y: 0,
            w: PARTIAL_W,
            h: PARTIAL_H,
        },
    ]
}

/// One timing line for a mode and area run.
#[must_use]
pub fn run_line(
    mode: &str,
    area: &str,
    update_ms: u128,
    spi_hz: u32,
    lut_line: &str,
    display_ms: u128,
) -> String {
    format!(
        "mode-table {mode} {area}: update done in {update_ms} ms spi={spi_hz} Hz; {lut_line}; display done in {display_ms} ms"
    )
}

/// Device boot path. Not compiled under `rustc --test` (no ESP-IDF on the host).
#[cfg(not(test))]
mod device {
    use e1003_core::power;
    use esp_idf_svc::hal::delay::FreeRtos;
    use esp_idf_svc::hal::gpio::Gpio4;
    use esp_idf_svc::hal::spi::SPI2;

    use super::DONE_LINE;
    use crate::{display, elapsed_ms, sleep};

    /// Draws the grey bars, times every mode and area, then deep-sleeps.
    pub fn run(
        boot: std::time::Instant,
        spi2: SPI2<'static>,
        pins: display::DisplayPins,
        wake_pin: Gpio4<'static>,
    ) {
        let mut panel = display::Panel::new(spi2, pins)
            .inspect_err(|e| log::error!("display pins: {e}"))
            .ok();
        let result = panel.as_mut().map(|p| p.mode_table(boot));
        match result {
            Some(Ok(())) => log::info!("{DONE_LINE}"),
            Some(Err(e)) => log::error!("mode-table failed: {e}"),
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
}

#[cfg(not(test))]
pub use device::run;

#[cfg(test)]
mod tests {
    use super::{DONE_LINE, MODES, PANEL_H, PANEL_W, PARTIAL_H, PARTIAL_W, areas, run_line};

    #[test]
    fn modes_are_the_eight_waveform_modes_in_issue_order() {
        let got: Vec<(&str, u16)> = MODES.iter().map(|m| (m.name, m.value)).collect();
        assert_eq!(
            got,
            vec![
                ("INIT", 0),
                ("DU", 1),
                ("GC16", 2),
                ("GL16", 3),
                ("GLR16", 4),
                ("GLD16", 5),
                ("DU4", 7),
                ("A2", 6),
            ]
        );
    }

    #[test]
    fn areas_are_full_frame_and_400x300() {
        let [full, partial] = areas(PANEL_W, PANEL_H);
        assert_eq!(full.name, "full");
        assert_eq!((full.x, full.y, full.w, full.h), (0, 0, PANEL_W, PANEL_H));
        assert_eq!(partial.name, "400x300");
        assert_eq!(
            (partial.x, partial.y, partial.w, partial.h),
            (0, 0, PARTIAL_W, PARTIAL_H)
        );
    }

    #[test]
    fn run_line_joins_mode_area_and_timings() {
        let line = run_line(
            "GC16",
            "full",
            861,
            12_000_000,
            "it8951 lut busy from 3 ms to 700 ms",
            700,
        );
        assert_eq!(
            line,
            "mode-table GC16 full: update done in 861 ms spi=12000000 Hz; it8951 lut busy from 3 ms to 700 ms; display done in 700 ms"
        );
    }

    #[test]
    fn done_line_matches_the_feature_name() {
        assert_eq!(DONE_LINE, "mode-table: done");
    }
}
