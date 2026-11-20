//! Microphone capture test build (feature `mic-test`, #293) for the hardware test #276.
//! No Wi-Fi. Each press of the right button ([`bsp::BUTTON_RIGHT`]) records [`RECORD_S`]
//! seconds, shows on-panel state (issue 300), logs level lines, then deep-sleeps after idle.
//!
//! Build values: `E1003_MIC_ENABLE=low` sets the enable on level to low (default high).
//! `E1003_MIC_DUMP=1` prints the PCM as frame lines (`mic_level`) after the result screen.
use std::time::Instant;

use e1003_core::input::ButtonEdge;
use e1003_core::mic_test::{self, Screen};
use e1003_core::power;
use e1003_core::refresh_policy::RefreshCounters;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{Input, PinDriver, Pins, Pull};
use esp_idf_svc::hal::i2s::I2S0;
use esp_idf_svc::hal::spi::SPI2;

use crate::mic::{Mic, MicPins};
use crate::mic_level::{self, EnableLevel};
use crate::{bsp, display, elapsed_ms, sleep};

/// Recording length in seconds.
pub const RECORD_S: usize = 5;
const RECORD_SAMPLES: usize = RECORD_S * mic_level::SAMPLE_RATE_HZ as usize;
const ENABLE: Option<&str> = option_env!("E1003_MIC_ENABLE");
const DUMP: Option<&str> = option_env!("E1003_MIC_DUMP");
const BAR_FULL_PX: u16 = 1584;

/// Waits for presses and records, then deep-sleeps after the idle time.
pub fn run(boot: Instant, spi2: SPI2<'static>, i2s0: I2S0<'static>, pins: Pins) {
    let level = EnableLevel::from_build(ENABLE);
    log::info!("{}", level.line());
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
    let mut panel = display::Panel::new(spi2, display_pins)
        .inspect_err(|e| log::error!("display pins: {e}"))
        .ok();
    let mic_pins = MicPins {
        data: pins.gpio41,
        clock: pins.gpio42,
        enable: pins.gpio38,
    };
    let mic = Mic::new(i2s0, mic_pins, level).inspect_err(|e| log::error!("mic: {e}"));
    let button = PinDriver::input(pins.gpio4, Pull::Up)
        .inspect_err(|e| log::error!("gpio{}: {e}", bsp::BUTTON_RIGHT));
    if let (Ok(mut mic), Ok(button)) = (mic, button) {
        let mut counters = RefreshCounters::default();
        if let Some(panel) = panel.as_mut() {
            if let Err(e) = panel.mic_screen(boot, &mut counters, Screen::Prompt, false) {
                log::error!("mic-test screen: {e}");
            }
        }
        log::info!("mic-test: press the right button to record {RECORD_S} s");
        wait_for_presses(boot, &mut mic, &button, panel.as_mut(), &mut counters);
    }
    if let Some(panel) = panel.as_mut() {
        let mut counters = RefreshCounters::default();
        if let Err(e) = panel.mic_screen(boot, &mut counters, Screen::Sleeping, false) {
            log::error!("mic-test sleep screen: {e}");
        }
    }
    if let Some(Err(e)) = panel.as_mut().map(display::Panel::power_off) {
        log::warn!("panel power off: {e}");
    }
    match sleep::home_button(pins.gpio4) {
        Ok(home) => {
            if let Err(e) = sleep::deep_sleep(&home) {
                log::error!("deep sleep: {e}");
            }
        }
        Err(e) => log::error!("home button: {e}"),
    }
}

fn wait_for_presses(
    boot: Instant,
    mic: &mut Mic,
    button: &PinDriver<'static, Input>,
    mut panel: Option<&mut display::Panel>,
    counters: &mut RefreshCounters,
) {
    let mut edge = ButtonEdge::default();
    let mut last_input = 0;
    let mut block = 0u32;
    loop {
        let now = elapsed_ms(boot);
        if power::sleep_due(last_input, now) {
            return;
        }
        if edge.read(button.is_low(), u32::try_from(now).unwrap_or(u32::MAX)) {
            if let Some(panel) = panel.as_mut() {
                if let Err(e) = panel.mic_screen(boot, counters, Screen::Recording, true) {
                    log::error!("mic-test recording screen: {e}");
                }
            }
            block = block.saturating_add(1);
            record(boot, mic, panel.as_deref_mut(), counters, block);
            last_input = elapsed_ms(boot);
        }
        FreeRtos::delay_ms(bsp::INPUT_POLL_MS);
    }
}

fn record(
    boot: Instant,
    mic: &mut Mic,
    panel: Option<&mut display::Panel>,
    counters: &mut RefreshCounters,
    block: u32,
) {
    log::info!("{}", mic.level().line());
    let pcm = match mic.record(RECORD_SAMPLES) {
        Ok(pcm) => pcm,
        Err(e) => {
            log::error!("mic-test record: {e}");
            return;
        }
    };
    let windows = pcm.chunks(mic_level::WINDOW_SAMPLES);
    for (start_ms, window) in (0u64..).step_by(100).zip(windows) {
        log::info!(
            "{}",
            mic_level::window_line(start_ms, &mic_level::levels(window))
        );
    }
    let total = mic_level::levels(&pcm);
    log::info!("{}", mic_level::summary_line(&total));
    if let Some(panel) = panel {
        let bar = mic_test::bar_px(total.rms, BAR_FULL_PX);
        let screen = Screen::Result {
            block,
            rms: total.rms,
            peak: total.peak,
            clipped: total.clipped,
            bar_px: bar,
        };
        match panel.mic_screen(boot, counters, screen, false) {
            Ok(()) => log::info!("mic-test screen bar={bar}px block={block}"),
            Err(e) => log::error!("mic-test screen: {e}"),
        }
    }
    if mic_level::dump_on(DUMP) {
        dump(&pcm);
    }
}

/// Prints the PCM as frame lines on stdout (not the log).
fn dump(pcm: &[i16]) {
    println!("{}", mic_level::begin_line(pcm.len()));
    for (seq, chunk) in pcm.chunks(mic_level::FRAME_SAMPLES).enumerate() {
        println!("{}", mic_level::encode_frame(seq, chunk));
    }
    let frames = pcm.len().div_ceil(mic_level::FRAME_SAMPLES);
    println!("{}", mic_level::end_line(frames, pcm.len()));
}
