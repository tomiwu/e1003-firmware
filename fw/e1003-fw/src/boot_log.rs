/// One boot phase with the milliseconds since boot.
#[must_use]
pub fn phase(name: &str, ms: u128) -> String {
    format!("boot {ms:>6} ms: {name}")
}

/// The times of the boot phases, in milliseconds from boot. `None` is a phase that did not run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BootTiming {
    /// The display pins are ready.
    pub display: Option<u128>,
    /// Wi-Fi is connected.
    pub wifi: Option<u128>,
    /// SNTP is done.
    pub sntp: Option<u128>,
    /// The month fetch is done.
    pub fetch: Option<u128>,
    /// The boot paint starts.
    pub paint: Option<u128>,
    /// The boot refresh is done.
    pub drawn: Option<u128>,
}

fn field(name: &str, ms: Option<u128>) -> String {
    ms.map_or_else(|| format!("{name}=-"), |ms| format!("{name}={ms}ms"))
}

/// The boot timing line with all phases (issue 119).
#[must_use]
pub fn timing(t: &BootTiming) -> String {
    let parts = [
        field("display", t.display),
        field("wifi", t.wifi),
        field("sntp", t.sntp),
        field("fetch", t.fetch),
        field("paint", t.paint),
        field("drawn", t.drawn),
    ];
    format!("boot timing {}", parts.join(" "))
}

/// A controller text field (zero padded bytes) as text. Bytes that are not printable
/// ASCII become `?`.
#[must_use]
pub fn controller_text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| {
            if b.is_ascii_graphic() || *b == b' ' {
                char::from(*b)
            } else {
                '?'
            }
        })
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// The device information line.
#[must_use]
pub fn dev_info(width: u16, height: u16, addr: u32, fw: &[u8], lut: &[u8]) -> String {
    format!(
        "it8951 {width}x{height} buf 0x{addr:08X} fw '{}' lut '{}'",
        controller_text(fw),
        controller_text(lut)
    )
}

/// The VCOM line. The controller reports VCOM as a positive number of mV. `written` is true
/// when the start wrote the board value because the read value was not valid.
#[must_use]
pub fn vcom(mv: u16, written: bool) -> String {
    let note = if written { " (written)" } else { "" };
    format!("it8951 vcom -{}.{:02} V{note}", mv / 1000, (mv % 1000) / 10)
}

/// The line of the cold-start read of `UP1SR+2` (issue 268): both reads and the kept value.
/// `fallback` marks reads that disagree or are not `0x0020` apart from bit 2.
#[must_use]
pub fn up1sr_start(first: u16, second: u16, kept: u16, fallback: bool) -> String {
    let note = if fallback {
        " WARN bad read, kept the constant"
    } else {
        ""
    };
    format!("it8951 up1sr 0x{first:04X}/0x{second:04X} kept 0x{kept:04X}{note}")
}

/// The line of the guard after a refresh that found a wrong `UP1SR+2` and wrote it again.
#[must_use]
pub fn up1sr_fix(read: u16, wrote: u16) -> String {
    format!("up1sr fix: read 0x{read:04X}, wrote 0x{wrote:04X}")
}

/// The bus settle delays of one refresh (issue 268). The loads come before the waveform. The
/// rest is mostly the LUT polls, which run while the waveform runs.
#[must_use]
pub fn bus_settle(load_us: u64, total_us: u64) -> String {
    format!("bus settle: load {load_us} us, refresh total {total_us} us")
}

/// The reset reason line, from the `Debug` text of the reset reason.
#[must_use]
pub fn reset_reason(name: &str) -> String {
    format!("reset reason {}", name.to_ascii_uppercase())
}

/// The load address read back from `LISAR`. A different value is a `FAIL`.
/// Kept for host tests and a future boot/test-setting check (issue 212: not between tap steps).
#[cfg(test)]
#[must_use]
pub fn lisar(read: u32, expected: u32) -> String {
    if read == expected {
        format!("it8951 lisar 0x{read:08X} OK")
    } else {
        format!("it8951 lisar 0x{read:08X} FAIL expected 0x{expected:08X}")
    }
}

/// The frame memory readback. Each probe is the panel pixel, the expected word (8 bits for each
/// pixel) and the read word.
#[cfg(test)]
#[must_use]
pub fn readback(probes: &[(u16, u16, u16)]) -> String {
    let bad: Vec<String> = probes
        .iter()
        .filter(|(_, expected, got)| expected != got)
        .map(|(at, expected, got)| format!("p{at} expected 0x{expected:04X} read 0x{got:04X}"))
        .collect();
    if bad.is_empty() {
        "it8951 readback OK".to_string()
    } else {
        format!("it8951 readback FAIL {}", bad.join(", "))
    }
}

/// The time of the busy phase of the LUT engine after the display command.
#[must_use]
pub fn lut_busy(from_ms: u32, to_ms: u32) -> String {
    format!("it8951 lut busy from {from_ms} ms to {to_ms} ms")
}

/// The line of the LUT wait after a display command. `from_ms` is `None` when the panel was
/// idle before `start_max_ms` and HRDY did not go low. A start at or after `start_ms` adds a
/// warning.
/// A late start is not an error: the refresh goes on.
#[must_use]
pub fn lut_wait(from_ms: Option<u32>, to_ms: u32, start_ms: u32, start_max_ms: u32) -> String {
    match from_ms {
        None => lut_idle(to_ms, start_max_ms),
        Some(from) if from >= start_ms => lut_late(from, to_ms, start_ms),
        Some(from) => lut_busy(from, to_ms),
    }
}

/// The line for an engine that got busy at or after the expected start limit.
#[must_use]
pub fn lut_late(from_ms: u32, to_ms: u32, start_ms: u32) -> String {
    format!(
        "{} WARN start later than {start_ms} ms",
        lut_busy(from_ms, to_ms)
    )
}

/// The line when the panel stayed idle before the start window ended.
#[must_use]
pub fn lut_idle(to_ms: u32, start_max_ms: u32) -> String {
    format!("it8951 lut idle at {to_ms} ms (within {start_max_ms} ms)")
}

/// The duration of a step (`load`, `display`). Host-test only after the ESPHome path (issue 212).
#[cfg(test)]
#[must_use]
pub fn step_done(name: &str, ms: u128) -> String {
    format!("{name} done in {ms} ms")
}

/// The pixel upload step with the SPI data clock (issue 127).
#[must_use]
pub fn update_done(ms: u128, spi_hz: u32) -> String {
    format!("update done in {ms} ms spi={spi_hz} Hz")
}

/// Time from refresh start to the first display command (issue 135, input for touch lag).
#[must_use]
pub fn refresh_to_display(ms: u128) -> String {
    format!("refresh to display {ms} ms")
}

/// One tap: draw, load, waveform and total times in milliseconds (issue 214).
#[must_use]
pub fn tap_latency(draw_ms: u128, load_ms: u128, waveform_ms: u128, total_ms: u128) -> String {
    format!(
        "tap latency: draw {draw_ms} ms, load {load_ms} ms, waveform {waveform_ms} ms, total {total_ms} ms"
    )
}

/// Time from the start of a tap refresh to the end of its first step, the DU feedback on the
/// touched element (issues 318, 335).
#[must_use]
pub fn tap_first_step(ms: u128) -> String {
    format!("tap to step 1 display done {ms} ms")
}

/// Time from the start of a tap refresh to the end of its final frame update (issue 335).
#[must_use]
pub fn tap_final(ms: u128) -> String {
    format!("tap to final frame done {ms} ms")
}

/// The draw parts of one tap in milliseconds: chrome, day list, lower widget (issue 231).
#[must_use]
pub fn tap_draw_parts(chrome_ms: u128, list_ms: u128, lower_ms: u128) -> String {
    format!("tap draw: chrome {chrome_ms} ms, list {list_ms} ms, lower {lower_ms} ms")
}

/// The load parts of one tap: area count, bytes, data load, display start and wait (issue 231).
#[must_use]
pub fn tap_load_parts(areas: usize, bytes: usize, data_ms: u128, wait_ms: u128) -> String {
    format!("tap load: {areas} areas, {bytes} B, data {data_ms} ms, display and wait {wait_ms} ms")
}

/// The deferred anti-ghost full GC16 when the device is idle (issue 246): load, waveform and
/// total times in milliseconds. It is not a tap.
#[must_use]
pub fn idle_full(load_ms: u128, waveform_ms: u128, total_ms: u128) -> String {
    format!("idle full: load {load_ms} ms, waveform {waveform_ms} ms, total {total_ms} ms")
}

/// The display starts of one tap (issue 236): the count of loaded areas, then the size and
/// the mode index of each display rectangle. One rectangle needs one waveform.
#[must_use]
pub fn tap_display(loads: usize, shown: &[(u16, u16, u16)]) -> String {
    let rects: Vec<String> = shown
        .iter()
        .map(|(w, h, mode)| format!("{w}x{h} mode {mode}"))
        .collect();
    format!(
        "tap display: {loads} loads, {} waveforms: {}",
        shown.len(),
        rects.join(", ")
    )
}

/// One refresh step after the LUT wait (issue 205, legacy host-test line).
#[cfg(test)]
#[must_use]
pub fn refresh_step(step: usize, mode: &str, w: u16, h: u16, lut_ms: u32) -> String {
    format!("refresh step {step}: {mode} {w}x{h} lut {lut_ms} ms")
}

/// Fields for one partial refresh step log line (issue 212).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartialStep {
    /// Step number in the tap (1-based).
    pub step: usize,
    /// Path letter: `A` (ESPHome) or `B` (two-pass).
    pub path: char,
    /// Pass number: `1` or `2` for two-pass; `1` for ESPHome.
    pub pass: u8,
    /// Controller mode index.
    pub mode_index: u16,
    /// Area width in pixels.
    pub w: u16,
    /// Area height in pixels.
    pub h: u16,
    /// Load time in milliseconds.
    pub load_ms: u128,
    /// LUT busy time in milliseconds (`0` when the path does not wait).
    pub lut_ms: u32,
}

/// One partial refresh step (issue 212 acceptance log line).
#[must_use]
pub fn refresh_step_partial(s: &PartialStep) -> String {
    format!(
        "refresh step {}: path {} pass {} mode {} {}x{} load {} ms lut {} ms",
        s.step, s.path, s.pass, s.mode_index, s.w, s.h, s.load_ms, s.lut_ms
    )
}

/// Boot log line for a battery read with pin mV, cell mV and percent.
#[must_use]
pub fn battery(pin_mv: u16, bat_mv: u16, percent: u8) -> String {
    format!("battery: pin {pin_mv} mV, bat {bat_mv} mV, {percent} %")
}

/// Boot log line when the pin mV does not map to a percent.
#[must_use]
pub fn battery_unknown(pin_mv: u16, bat_mv: u16) -> String {
    format!("battery: pin {pin_mv} mV, bat {bat_mv} mV, unknown")
}

/// Low-battery state line for one wake.
#[must_use]
pub fn battery_low(percent: u8) -> String {
    format!("battery low ({percent} %)")
}

/// Names of the display pins, in the order of `bsp::DISPLAY_PINS`.
pub const PIN_NAMES: [&str; 8] = [
    "sclk", "miso", "mosi", "cs", "panel_en", "rst", "hrdy", "ite_en",
];

/// The pin map line, so a boot log shows which GPIOs the build uses.
#[must_use]
pub fn pins(gpios: &[u8; 8]) -> String {
    let parts: Vec<String> = PIN_NAMES
        .iter()
        .zip(gpios)
        .map(|(name, gpio)| format!("{name}={gpio}"))
        .collect();
    format!("pins {}", parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_line_has_padded_ms() {
        assert_eq!(phase("power on", 512), "boot    512 ms: power on");
    }

    #[test]
    fn timing_line_lists_the_phases_in_order() {
        let t = BootTiming {
            display: Some(12),
            wifi: Some(4_100),
            sntp: Some(5_250),
            fetch: Some(7_300),
            paint: Some(7_310),
            drawn: Some(19_400),
        };
        assert_eq!(
            timing(&t),
            "boot timing display=12ms wifi=4100ms sntp=5250ms fetch=7300ms paint=7310ms \
             drawn=19400ms"
        );
    }

    #[test]
    fn timing_line_marks_a_missing_phase() {
        let t = BootTiming {
            display: Some(9),
            ..BootTiming::default()
        };
        assert_eq!(
            timing(&t),
            "boot timing display=9ms wifi=- sntp=- fetch=- paint=- drawn=-"
        );
    }

    #[test]
    fn controller_text_stops_at_zero_and_masks_bytes() {
        assert_eq!(controller_text(b"M841_TFA2812\0\0\0\0"), "M841_TFA2812");
        assert_eq!(controller_text(b"AB\x01C  \0x"), "AB?C");
        assert_eq!(controller_text(b""), "");
    }

    #[test]
    fn pins_line_names_each_gpio() {
        assert_eq!(
            pins(&[7, 8, 9, 10, 11, 12, 13, 21]),
            "pins sclk=7 miso=8 mosi=9 cs=10 panel_en=11 rst=12 hrdy=13 ite_en=21"
        );
    }

    #[test]
    fn dev_info_line() {
        assert_eq!(
            dev_info(1872, 1404, 0x0012_3456, b"FW-TEST\0", b"LUT1\0"),
            "it8951 1872x1404 buf 0x00123456 fw 'FW-TEST' lut 'LUT1'"
        );
    }

    #[test]
    fn vcom_line_in_volts() {
        assert_eq!(vcom(1400, false), "it8951 vcom -1.40 V");
        assert_eq!(vcom(1530, false), "it8951 vcom -1.53 V");
        assert_eq!(vcom(95, false), "it8951 vcom -0.09 V");
        assert_eq!(vcom(1400, true), "it8951 vcom -1.40 V (written)");
    }

    #[test]
    fn up1sr_and_settle_lines() {
        assert_eq!(
            up1sr_start(0x0020, 0x0020, 0x0020, false),
            "it8951 up1sr 0x0020/0x0020 kept 0x0020"
        );
        assert_eq!(
            up1sr_start(0x0020, 0xBE78, 0x0020, true),
            "it8951 up1sr 0x0020/0xBE78 kept 0x0020 WARN bad read, kept the constant"
        );
        assert_eq!(
            up1sr_fix(0x0E78, 0x0020),
            "up1sr fix: read 0x0E78, wrote 0x0020"
        );
        assert_eq!(
            bus_settle(1940, 6320),
            "bus settle: load 1940 us, refresh total 6320 us"
        );
    }

    #[test]
    fn reset_reason_line_is_upper_case() {
        assert_eq!(reset_reason("PowerOn"), "reset reason POWERON");
    }

    #[test]
    fn battery_lines_use_pin_bat_and_percent() {
        assert_eq!(
            battery(1702, 3404, 11),
            "battery: pin 1702 mV, bat 3404 mV, 11 %"
        );
        assert_eq!(
            battery_unknown(100, 200),
            "battery: pin 100 mV, bat 200 mV, unknown"
        );
        assert_eq!(battery_low(15), "battery low (15 %)");
        assert_eq!(battery_low(0), "battery low (0 %)");
    }

    #[test]
    fn lisar_line_checks_the_address() {
        assert_eq!(lisar(0x3D_BE78, 0x3D_BE78), "it8951 lisar 0x003DBE78 OK");
        assert_eq!(
            lisar(0, 0x3D_BE78),
            "it8951 lisar 0x00000000 FAIL expected 0x003DBE78"
        );
    }

    #[test]
    fn readback_line_names_the_bad_words() {
        assert_eq!(
            readback(&[(0, 0xF0F0, 0xF0F0), (468, 1, 1)]),
            "it8951 readback OK"
        );
        assert_eq!(
            readback(&[(0, 0xF0F0, 0xF0F0), (468, 0xB0B0, 0)]),
            "it8951 readback FAIL p468 expected 0xB0B0 read 0x0000"
        );
    }

    #[test]
    fn lut_and_step_lines() {
        assert_eq!(lut_busy(2, 640), "it8951 lut busy from 2 ms to 640 ms");
        assert_eq!(
            lut_idle(1000, 1000),
            "it8951 lut idle at 1000 ms (within 1000 ms)"
        );
        assert_eq!(
            lut_late(300, 2219, 100),
            "it8951 lut busy from 300 ms to 2219 ms WARN start later than 100 ms"
        );
        assert_eq!(step_done("load", 2700), "load done in 2700 ms");
        assert_eq!(
            update_done(861, 12_000_000),
            "update done in 861 ms spi=12000000 Hz"
        );
        assert_eq!(refresh_to_display(42), "refresh to display 42 ms");
        assert_eq!(
            tap_latency(70, 800, 400, 1270),
            "tap latency: draw 70 ms, load 800 ms, waveform 400 ms, total 1270 ms"
        );
        assert_eq!(tap_first_step(380), "tap to step 1 display done 380 ms");
        assert_eq!(tap_final(1420), "tap to final frame done 1420 ms");
        assert_eq!(
            tap_draw_parts(40, 120, 200),
            "tap draw: chrome 40 ms, list 120 ms, lower 200 ms"
        );
        assert_eq!(
            tap_load_parts(2, 245_760, 310, 1010),
            "tap load: 2 areas, 245760 B, data 310 ms, display and wait 1010 ms"
        );
        assert_eq!(
            idle_full(900, 1100, 2010),
            "idle full: load 900 ms, waveform 1100 ms, total 2010 ms"
        );
        assert_eq!(
            tap_display(4, &[(1120, 1365, 2)]),
            "tap display: 4 loads, 1 waveforms: 1120x1365 mode 2"
        );
        assert_eq!(
            tap_display(3, &[(48, 12, 1), (100, 210, 2)]),
            "tap display: 3 loads, 2 waveforms: 48x12 mode 1, 100x210 mode 2"
        );
        assert_eq!(lut_wait(Some(3), 700, 100, 1000), lut_busy(3, 700));
        assert_eq!(lut_wait(Some(99), 700, 100, 1000), lut_busy(99, 700));
        assert_eq!(lut_wait(Some(100), 700, 100, 1000), lut_late(100, 700, 100));
        assert_eq!(lut_wait(None, 1000, 100, 1000), lut_idle(1000, 1000));
        assert!(!lut_wait(Some(300), 2219, 100, 1000).contains("FAIL"));
        assert_eq!(
            refresh_step(1, "GL16", 320, 96, 190),
            "refresh step 1: GL16 320x96 lut 190 ms"
        );
        assert_eq!(
            refresh_step_partial(&PartialStep {
                step: 1,
                path: 'A',
                pass: 1,
                mode_index: 2,
                w: 320,
                h: 96,
                load_ms: 190,
                lut_ms: 0,
            }),
            "refresh step 1: path A pass 1 mode 2 320x96 load 190 ms lut 0 ms"
        );
    }
}
