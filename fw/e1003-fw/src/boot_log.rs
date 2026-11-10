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

/// The VCOM line. The controller reports VCOM as a positive number of mV.
#[must_use]
pub fn vcom(mv: u16) -> String {
    format!("it8951 vcom -{}.{:02} V", mv / 1000, (mv % 1000) / 10)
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
        assert_eq!(vcom(1400), "it8951 vcom -1.40 V");
        assert_eq!(vcom(1530), "it8951 vcom -1.53 V");
        assert_eq!(vcom(95), "it8951 vcom -0.09 V");
    }
}
