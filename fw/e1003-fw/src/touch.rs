//! GT911 touch reader (issue 023): own minimal reader on the shared I2C0 bus, address 0x5D.
//! Only the first point is read. The core `input` module does the debounce and the routing.

use std::time::Duration;

use esp_idf_svc::hal::delay::{FreeRtos, TickType};
use esp_idf_svc::hal::gpio::{Gpio2, Gpio48, Output, PinDriver};
use esp_idf_svc::hal::i2c::I2cDriver;
use esp_idf_svc::sys::EspError;

use crate::bsp;

/// Status register: bit 7 = new data, bits 0..3 = point count.
const REG_STATUS: [u8; 2] = [0x81, 0x4E];
/// First point: x low, x high, y low, y high.
const REG_POINT1: [u8; 2] = [0x81, 0x50];

fn ticks() -> u32 {
    TickType::from(Duration::from_millis(bsp::I2C_TIMEOUT_MS)).0
}

/// One read of the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// No new data: the last state stays.
    NoData,
    /// No finger on the panel.
    Up,
    /// A finger at the raw point.
    Down(u16, u16),
}

/// Keeps the reset pin high while the controller runs.
pub struct Touch {
    _rst: PinDriver<'static, Output>,
}

impl Touch {
    /// Resets the GT911 with INT low, so it takes address 0x5D (GT911 datasheet, power-on
    /// sequence). Then INT is released as an input.
    ///
    /// # Errors
    /// Pin setup error.
    pub fn new(rst: Gpio48<'static>, int: Gpio2<'static>) -> Result<Self, EspError> {
        let mut rst = PinDriver::output(rst)?;
        let mut int = PinDriver::output(int)?;
        rst.set_low()?;
        int.set_low()?;
        FreeRtos::delay_ms(11);
        rst.set_high()?;
        FreeRtos::delay_ms(6);
        // Dropping the driver sets INT back to a floating input.
        drop(int);
        FreeRtos::delay_ms(50);
        log::info!(
            "gt911 addr {:#04x} int={} rst={}",
            bsp::TOUCH_ADDR,
            bsp::TOUCH_INT,
            bsp::TOUCH_RST
        );
        Ok(Self { _rst: rst })
    }

    /// Reads the first point and clears the status.
    ///
    /// # Errors
    /// I2C error.
    pub fn read(&mut self, i2c: &mut I2cDriver<'static>) -> Result<Reading, EspError> {
        let mut status = [0u8; 1];
        i2c.write_read(bsp::TOUCH_ADDR, &REG_STATUS, &mut status, ticks())?;
        let [s] = status;
        if s & 0x80 == 0 {
            return Ok(Reading::NoData);
        }
        let reading = if s & 0x0F == 0 {
            Reading::Up
        } else {
            let mut p = [0u8; 4];
            i2c.write_read(bsp::TOUCH_ADDR, &REG_POINT1, &mut p, ticks())?;
            let [xl, xh, yl, yh] = p;
            Reading::Down(u16::from_le_bytes([xl, xh]), u16::from_le_bytes([yl, yh]))
        };
        let [hi, lo] = REG_STATUS;
        i2c.write(bsp::TOUCH_ADDR, &[hi, lo, 0], ticks())?;
        Ok(reading)
    }
}
