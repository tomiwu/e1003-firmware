//! Boot log lines. Pure std code, so the host can test it with `rustc --test`.
//! The lines contain no personal data: only phases, times and controller facts.

/// One boot phase with the milliseconds since boot.
#[must_use]
pub fn phase(name: &str, ms: u128) -> String {
    format!("boot {ms:>6} ms: {name}")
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

/// The reset reason line, from the `Debug` text of the reset reason.
#[must_use]
pub fn reset_reason(name: &str) -> String {
    format!("reset reason {}", name.to_ascii_uppercase())
}

/// The load address read back from `LISAR`. A different value is a `FAIL`.
#[must_use]
pub fn lisar(read: u32, expected: u32) -> String {
    if read == expected {
        format!("it8951 lisar 0x{read:08X} OK")
    } else {
        format!("it8951 lisar 0x{read:08X} FAIL expected 0x{expected:08X}")
    }
}

/// The frame memory readback. Each probe is the word index, the sent word and the read word.
#[must_use]
pub fn readback(probes: &[(usize, u16, u16)]) -> String {
    let bad: Vec<String> = probes
        .iter()
        .filter(|(_, sent, got)| sent != got)
        .map(|(at, sent, got)| format!("w{at} sent 0x{sent:04X} read 0x{got:04X}"))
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

/// The line for an engine that never got busy.
#[must_use]
pub fn lut_never_busy(waited_ms: u32) -> String {
    format!("it8951 lut never busy within {waited_ms} ms FAIL")
}

/// The duration of a step (`load`, `display`).
#[must_use]
pub fn step_done(name: &str, ms: u128) -> String {
    format!("{name} done in {ms} ms")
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
    fn reset_reason_line_is_upper_case() {
        assert_eq!(reset_reason("PowerOn"), "reset reason POWERON");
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
            readback(&[(0, 0xFFFF, 0xFFFF), (117, 1, 1)]),
            "it8951 readback OK"
        );
        assert_eq!(
            readback(&[(0, 0xFFFF, 0xFFFF), (117, 0x1234, 0)]),
            "it8951 readback FAIL w117 sent 0x1234 read 0x0000"
        );
    }

    #[test]
    fn lut_and_step_lines() {
        assert_eq!(lut_busy(2, 640), "it8951 lut busy from 2 ms to 640 ms");
        assert_eq!(
            lut_never_busy(100),
            "it8951 lut never busy within 100 ms FAIL"
        );
        assert_eq!(step_done("load", 2700), "load done in 2700 ms");
    }
}
