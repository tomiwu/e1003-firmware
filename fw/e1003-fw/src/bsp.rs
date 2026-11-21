//! Board support: the pin map and bus settings of the reTerminal E1003 (PRD section 4).
//! Pure constants, so the host can test them with `rustc --test`.

/// SPI2 clock.
pub const SPI_SCLK: u8 = 7;
/// SPI2 MISO (controller to ESP32).
pub const SPI_MISO: u8 = 8;
/// SPI2 MOSI (ESP32 to controller).
pub const SPI_MOSI: u8 = 9;
/// IT8951 chip select (driven by hand, active low).
pub const IT8951_CS: u8 = 10;
/// Panel power enable.
pub const PANEL_EN: u8 = 11;
/// IT8951 reset (active low).
pub const IT8951_RST: u8 = 12;
/// IT8951 HRDY (low = busy).
pub const IT8951_HRDY: u8 = 13;
/// IT8951 power enable.
pub const ITE_EN: u8 = 21;

/// Wait after the power enables go high, in milliseconds.
pub const POWER_ON_MS: u32 = 500;
/// Wait with both power enables low before they go high, in milliseconds.
pub const POWER_OFF_MS: u32 = 100;
/// SPI clock for the controller start (reset, `SYS_RUN`, device info, VCOM).
pub const SPI_INIT_HZ: u32 = 1_000_000;
/// SPI clock after the IT8951 init for pixel upload and display (issue 214: 20 MHz).
pub const SPI_DATA_HZ: u32 = {
    const RAW: &str = match option_env!("E1003_SPI_DATA_HZ") {
        Some(v) => v,
        None => "20000000",
    };
    parse_hz(RAW)
};

const fn parse_hz(s: &str) -> u32 {
    let bytes = s.as_bytes();
    let mut n: u32 = 0;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b >= b'0' && b <= b'9' {
            n = n * 10 + (b - b'0') as u32;
        }
        i += 1;
    }
    n
}
/// SPI clock after the IT8951 init for register and memory reads and one-word writes
/// (issue 268). Reads at 20 MHz sometimes returned the reply of the read before. `ESPHome` reads
/// at 4 MHz and Zephyr at 10 MHz. Only the pixel chunks use [`SPI_DATA_HZ`].
pub const SPI_READ_HZ: u32 = 10_000_000;
/// DMA transfer size of the SPI driver in bytes (matches the driver image-load chunk).
pub const SPI_DMA_BYTES: usize = 8192;
/// Longest HRDY wait in one transport phase, in milliseconds.
pub const HRDY_PHASE_TIMEOUT_MS: u32 = 3000;

/// I2C0 data (touch, RTC, sensor, charger).
pub const I2C_SDA: u8 = 19;
/// I2C0 clock.
pub const I2C_SCL: u8 = 20;
/// I2C0 clock rate.
pub const I2C_HZ: u32 = 400_000;
/// Longest wait for one I2C transfer, in milliseconds.
pub const I2C_TIMEOUT_MS: u64 = 100;
/// PCF8563 RTC address.
pub const RTC_ADDR: u8 = 0x51;
/// GT911 touch controller address (INT low at reset release).
pub const TOUCH_ADDR: u8 = 0x5D;
/// GT911 interrupt pin (also the address strap at reset).
pub const TOUCH_INT: u8 = 2;
/// GT911 reset (active low).
pub const TOUCH_RST: u8 = 48;
/// Green Refresh button (active low).
pub const BUTTON_REFRESH: u8 = 3;
/// Right white button (active low, deep sleep wake pin).
pub const BUTTON_RIGHT: u8 = 4;
/// Left white button (active low).
pub const BUTTON_LEFT: u8 = 5;
/// Right white button in the calendar build (today + fetch).
pub const BUTTON_HOME: u8 = BUTTON_RIGHT;
/// Left white button (no action in the calendar build yet).
pub const BUTTON_THIRD: u8 = BUTTON_LEFT;
/// Battery sense ADC pin (ADC1 channel 0). A divider halves the cell voltage.
pub const BATTERY_ADC: u8 = 1;
/// Battery divider enable (high = divider on). The pin stays low except during a read.
pub const BATTERY_EN: u8 = 40;
/// Wait after the divider enable goes high, in milliseconds.
pub const BATTERY_SETTLE_MS: u32 = 10;
/// Wait after the ADC channel exists, before the divider goes high, in milliseconds.
pub const BATTERY_ADC_READY_MS: u32 = 5;
/// Input poll period of the idle loop, in milliseconds.
pub const INPUT_POLL_MS: u32 = 20;
/// Longest wait for the first SNTP sync, in seconds.
pub const SNTP_TIMEOUT_S: u64 = 10;

/// All pins of the display path, for the overlap check.
pub const DISPLAY_PINS: [u8; 8] = [
    SPI_SCLK,
    SPI_MISO,
    SPI_MOSI,
    IT8951_CS,
    PANEL_EN,
    IT8951_RST,
    IT8951_HRDY,
    ITE_EN,
];

/// PDM microphone data (I2S0 PDM RX, PRD voice-ask section 4). Only the `mic-test` build
/// uses the microphone now; the voice-ask recording uses the same pins, `mic` and `ask_audio`.
#[cfg(any(test, feature = "mic-test"))]
pub const MIC_DATA: u8 = 41;
/// PDM microphone clock.
#[cfg(any(test, feature = "mic-test"))]
pub const MIC_CLOCK: u8 = 42;
/// PDM microphone enable. The default on level is high (PRD voice-ask OI-2).
#[cfg(any(test, feature = "mic-test"))]
pub const MIC_ENABLE: u8 = 38;
/// I2S DMA buffers of the microphone (internal SRAM, PRD voice-ask section 12).
#[cfg(any(test, feature = "mic-test"))]
pub const MIC_DMA_BUFFERS: u32 = 8;
/// Frames (one 16-bit mono sample each) in one microphone DMA buffer: one VAD frame.
#[cfg(any(test, feature = "mic-test"))]
pub const MIC_DMA_FRAMES: u32 = 256;
/// Bytes of one microphone DMA buffer, also the size of one read.
#[cfg(any(test, feature = "mic-test"))]
pub const MIC_DMA_BUFFER_BYTES: usize = MIC_DMA_FRAMES as usize * 2;
/// Bytes of all microphone DMA buffers (8 KiB or less; 128 ms of audio).
#[cfg(any(test, feature = "mic-test"))]
pub const MIC_DMA_BYTES: usize = MIC_DMA_BUFFERS as usize * MIC_DMA_BUFFER_BYTES;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_match_the_prd() {
        assert_eq!((SPI_SCLK, SPI_MISO, SPI_MOSI), (7, 8, 9));
        assert_eq!((IT8951_CS, IT8951_HRDY, IT8951_RST), (10, 13, 12));
        assert_eq!((PANEL_EN, ITE_EN), (11, 21));
        assert_eq!((I2C_SDA, I2C_SCL, RTC_ADDR), (19, 20, 0x51));
        assert!(!DISPLAY_PINS.contains(&I2C_SDA) && !DISPLAY_PINS.contains(&I2C_SCL));
        assert_eq!((BATTERY_ADC, BATTERY_EN), (1, 40));
        assert!(!DISPLAY_PINS.contains(&BATTERY_ADC) && !DISPLAY_PINS.contains(&BATTERY_EN));
        assert_eq!((TOUCH_ADDR, TOUCH_INT, TOUCH_RST), (0x5D, 2, 48));
        assert_eq!((BUTTON_REFRESH, BUTTON_RIGHT, BUTTON_LEFT), (3, 4, 5));
        assert_eq!((BUTTON_HOME, BUTTON_THIRD), (BUTTON_RIGHT, BUTTON_LEFT));
        assert_eq!((MIC_DATA, MIC_CLOCK, MIC_ENABLE), (41, 42, 38));
        assert_eq!(
            (MIC_DMA_BUFFERS, MIC_DMA_FRAMES, MIC_DMA_BYTES),
            (8, 256, 4096)
        );
        assert!(
            MIC_DMA_BYTES <= 8192,
            "PRD voice-ask section 12: 8 KiB or less"
        );
        for pin in [
            MIC_DATA,
            MIC_CLOCK,
            MIC_ENABLE,
            TOUCH_INT,
            TOUCH_RST,
            BUTTON_REFRESH,
            BUTTON_RIGHT,
            BUTTON_LEFT,
        ] {
            assert!(!DISPLAY_PINS.contains(&pin), "pin {pin} is a display pin");
        }
    }

    #[test]
    fn display_pins_are_all_different() {
        for (i, a) in DISPLAY_PINS.iter().enumerate() {
            assert!(!DISPLAY_PINS[i + 1..].contains(a), "pin {a} is used twice");
        }
    }

    #[test]
    fn data_clock_is_faster_than_init_clock() {
        assert_eq!(SPI_INIT_HZ, 1_000_000);
        assert_eq!(SPI_DATA_HZ, 20_000_000);
        assert!(SPI_DATA_HZ > SPI_INIT_HZ);
        assert!(SPI_READ_HZ <= 10_000_000);
        assert!(SPI_READ_HZ > SPI_INIT_HZ && SPI_READ_HZ < SPI_DATA_HZ);
        assert!(POWER_OFF_MS >= 100);
        assert_eq!(SPI_DMA_BYTES, 8192);
        assert_eq!(SPI_DMA_BYTES % 2, 0);
    }
}
