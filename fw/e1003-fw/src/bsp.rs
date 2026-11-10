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
/// SPI clock for the controller start (`SYS_RUN`, device info, VCOM).
pub const SPI_INIT_HZ: u32 = 1_000_000;
/// SPI clock for image loads.
pub const SPI_IMAGE_HZ: u32 = 10_000_000;
/// DMA transfer size of the SPI driver in bytes (the image load sends 4 KiB chunks).
pub const SPI_DMA_BYTES: usize = 4096;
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
    }

    #[test]
    fn display_pins_are_all_different() {
        for (i, a) in DISPLAY_PINS.iter().enumerate() {
            assert!(!DISPLAY_PINS[i + 1..].contains(a), "pin {a} is used twice");
        }
    }

    #[test]
    fn image_clock_is_faster_than_init_clock() {
        assert!(SPI_IMAGE_HZ > SPI_INIT_HZ);
        assert_eq!(SPI_DMA_BYTES % 2, 0);
    }
}
