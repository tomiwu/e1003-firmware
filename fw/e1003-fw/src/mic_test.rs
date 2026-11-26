use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use e1003_core::input::ButtonEdge;
use e1003_core::mic_test::{self, Capture, Screen};
use e1003_core::power::{self, Ext1WakeReason, Wake};
use e1003_core::refresh_policy::RefreshCounters;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::Pins;
use esp_idf_svc::hal::i2s::I2S0;
use esp_idf_svc::hal::spi::SPI2;

use crate::ask_audio::{self, AskBuffer, Flow};
use crate::mic::{Mic, MicPins};
use crate::mic_level::{self, EnableLevel};
use crate::{bsp, display, elapsed_ms, ext1_wake, sleep};

const ENABLE: Option<&str> = option_env!("E1003_MIC_ENABLE");
const DUMP: Option<&str> = option_env!("E1003_MIC_DUMP");
const HEARD_RMS: Option<&str> = option_env!("E1003_MIC_HEARD_RMS");
const COUNTDOWN: Option<&str> = option_env!("E1003_MIC_COUNTDOWN");
/// Waits for presses and records, then deep-sleeps after the idle time.
pub fn run(boot: Instant, spi2: SPI2<'static>, i2s0: I2S0<'static>, pins: Pins) {
    let wake = sleep::wake_cause();
    let ext1 = ext1_wake::reason();
    if let Some(line) = ext1_wake::detail_line(wake, ext1) {
        log::info!("{line}");
    }
    let ask_wake = wake == Wake::Button && ext1 == Ext1WakeReason::AskButton;
    let level = EnableLevel::from_build(ENABLE);
    log::info!("{}", level.line());
    let mic_pins = MicPins {
        data: pins.gpio41,
        clock: pins.gpio42,
        enable: pins.gpio38,
    };
    let mut mic = match Mic::new(i2s0, mic_pins, level) {
        Ok(mic) => mic,
        Err(e) => {
            log::error!("mic: {e}");
            return;
        }
    };
    let button = sleep::home_button(pins.gpio4)
        .inspect_err(|e| log::error!("gpio{}: {e}", bsp::BUTTON_RIGHT))
        .ok();
    let mut counters = RefreshCounters::default();
    let mut block = 0u32;
    if ask_wake {
        log::info!(
            "{}",
            ask_audio::mark_line(ask_audio::Mark::Press, elapsed_ms(boot))
        );
        block = block.saturating_add(1);
        record(boot, &mut mic, None, &mut counters, block);
    }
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
    if let Some(button) = button.as_ref() {
        if !ask_wake {
            show(boot, panel.as_mut(), &mut counters, Screen::Prompt);
            log::info!(
                "mic-test: press the right button to record {} s",
                mic_test::RECORD_S
            );
        }
        wait_for_presses(boot, &mut mic, button, panel.as_mut(), &mut counters, block);
    }
    show(boot, panel.as_mut(), &mut counters, Screen::Sleeping);
    if let Some(Err(e)) = panel.as_mut().map(display::Panel::power_off) {
        log::warn!("panel power off: {e}");
    }
    if let Some(Err(e)) = button
        .as_ref()
        .map(|b| sleep::deep_sleep(b, power::WAKE_EVERY_S))
    {
        log::error!("deep sleep: {e}");
    }
}

fn wait_for_presses(
    boot: Instant,
    mic: &mut Mic,
    button: &sleep::HomeButton,
    mut panel: Option<&mut display::Panel>,
    counters: &mut RefreshCounters,
    mut block: u32,
) {
    let mut edge = ButtonEdge::default();
    let mut last_input = elapsed_ms(boot);
    loop {
        let now = elapsed_ms(boot);
        if power::sleep_due(last_input, now) {
            return;
        }
        if edge.read(button.is_low(), u32::try_from(now).unwrap_or(u32::MAX)) {
            log::info!("{}", ask_audio::mark_line(ask_audio::Mark::Press, now));
            block = block.saturating_add(1);
            record(boot, mic, panel.as_deref_mut(), counters, block);
            last_input = elapsed_ms(boot);
        }
        FreeRtos::delay_ms(bsp::INPUT_POLL_MS);
    }
}

fn show(
    boot: Instant,
    panel: Option<&mut display::Panel>,
    counters: &mut RefreshCounters,
    screen: Screen,
) {
    if let Some(Err(e)) = panel.map(|p| p.mic_screen(boot, counters, screen)) {
        log::error!("mic-test screen: {e}");
    }
}

fn record(
    boot: Instant,
    mic: &mut Mic,
    mut panel: Option<&mut display::Panel>,
    counters: &mut RefreshCounters,
    block: u32,
) {
    let reserve_ms = elapsed_ms(boot);
    let mut buf = match AskBuffer::new() {
        Ok(buf) => buf,
        Err(e) => {
            log::error!("mic-test buffer: {e}");
            return;
        }
    };
    let took = elapsed_ms(boot).saturating_sub(reserve_ms);
    log::info!("{}", ask_audio::reserve_line(buf.capacity_bytes(), took));
    log::info!("{}", mic.level().line());
    if !capture(boot, mic, &mut buf, panel.as_deref_mut(), counters) {
        return;
    }
    report(boot, panel, counters, block, buf.samples());
    let samples = buf.samples().len();
    log::info!("{}", ask_audio::free_line(buf.free(), samples));
}

/// Starts the microphone in its own thread first, then draws the recording screen, so the
/// panel refresh does not delay the first sample (VA-N1). This thread fills `buf` from the
/// channel and draws the countdown.
fn capture(
    boot: Instant,
    mic: &mut Mic,
    buf: &mut AskBuffer,
    mut panel: Option<&mut display::Panel>,
    counters: &mut RefreshCounters,
) -> bool {
    let countdown = mic_test::countdown_on(COUNTDOWN);
    let want = usize::from(mic_test::RECORD_S) * mic_level::SAMPLE_RATE_HZ as usize;
    let stop = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel::<(u64, Vec<u8>)>();
    thread::scope(|s| {
        let stop = &stop;
        let Some(job) = thread::Builder::new()
            .stack_size(crate::mic::STREAM_STACK)
            .spawn_scoped(s, move || {
                mic.stream(boot, stop, &tx).map_err(|e| e.to_string())
            })
            .inspect_err(|e| log::error!("mic-test thread: {e}"))
            .ok()
        else {
            return false;
        };
        let left = mic_test::countdown_at(countdown, 0);
        show(
            boot,
            panel.as_deref_mut(),
            counters,
            Screen::Recording { left },
        );
        let mut on_frame = |end: usize, _: &[i16]| {
            let before = end.saturating_sub(ask_audio::FRAME_SAMPLES);
            let step = mic_level::second_mark(before, end, want)
                .and_then(|done_s| mic_test::countdown_at(countdown, done_s))
                .zip(panel.as_deref_mut());
            if let Some((left, panel)) = step
                && let Err(e) = panel.mic_countdown(boot, counters, left)
            {
                log::error!("mic-test countdown: {e}");
            }
            if end >= want { Flow::Stop } else { Flow::More }
        };
        buf.fill(rx.into_iter().map(|(_, chunk)| chunk), &mut on_frame);
        stop.store(true, Ordering::Relaxed);
        match job.join() {
            Ok(Ok(())) => true,
            Ok(Err(e)) => {
                log::error!("mic-test record: {e}");
                false
            }
            Err(_) => {
                log::error!("mic-test record: the mic thread panicked");
                false
            }
        }
    })
}

fn report(
    boot: Instant,
    panel: Option<&mut display::Panel>,
    counters: &mut RefreshCounters,
    block: u32,
    pcm: &[i16],
) {
    let mut window_rms = 0;
    let windows = pcm.chunks(mic_level::WINDOW_SAMPLES);
    for (start_ms, window) in (0u64..).step_by(100).zip(windows) {
        let levels = mic_level::levels(window);
        window_rms = window_rms.max(levels.rms);
        log::info!("{}", mic_level::window_line(start_ms, &levels));
    }
    let total = mic_level::levels(pcm);
    log::info!("{}", mic_level::summary_line(&total));
    let capture = Capture {
        recording: block,
        window_rms,
        rms: total.rms,
        peak: total.peak,
        clipped: total.clipped,
        threshold: mic_test::heard_rms_from_build(HEARD_RMS),
    };
    log::info!(
        "mic-test result={} window_rms={window_rms} block={block}",
        capture.verdict().text()
    );
    show(boot, panel, counters, Screen::Result(capture));
    if mic_level::dump_on(DUMP) {
        dump(pcm);
    }
}

fn dump(pcm: &[i16]) {
    println!("{}", mic_level::begin_line(pcm.len()));
    for (seq, chunk) in pcm.chunks(mic_level::FRAME_SAMPLES).enumerate() {
        println!("{}", mic_level::encode_frame(seq, chunk));
    }
    let frames = pcm.len().div_ceil(mic_level::FRAME_SAMPLES);
    println!("{}", mic_level::end_line(frames, pcm.len()));
}
