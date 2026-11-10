//! PCF8563 real-time clock on I2C0 (address 0x51) and SNTP (issue 020).
//! The RTC keeps UTC; core `clock::to_local` gives Warsaw time.

use std::error::Error;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use e1003_core::clock::{self, DateTime, REG_SECONDS};
use esp_idf_svc::hal::delay::{FreeRtos, TickType};
use esp_idf_svc::hal::gpio::{Gpio19, Gpio20};
use esp_idf_svc::hal::i2c::{I2C0, I2cConfig, I2cDriver};
use esp_idf_svc::hal::units::Hertz;
use esp_idf_svc::sntp::{EspSntp, SyncStatus};

use crate::bsp;

type RtcResult<T> = Result<T, Box<dyn Error>>;

fn ticks() -> u32 {
    TickType::from(Duration::from_millis(bsp::I2C_TIMEOUT_MS)).0
}

/// The PCF8563 on the shared I2C0 bus.
pub struct Rtc {
    i2c: I2cDriver<'static>,
}

impl Rtc {
    /// Starts I2C0 at 400 kHz.
    ///
    /// # Errors
    /// The I2C driver error.
    pub fn new(i2c0: I2C0<'static>, sda: Gpio19<'static>, scl: Gpio20<'static>) -> RtcResult<Self> {
        log::info!(
            "i2c0 sda={} scl={} {} Hz",
            bsp::I2C_SDA,
            bsp::I2C_SCL,
            bsp::I2C_HZ
        );
        let config = I2cConfig::new().baudrate(Hertz(bsp::I2C_HZ));
        Ok(Self {
            i2c: I2cDriver::new(i2c0, sda, scl, &config)?,
        })
    }

    /// The shared I2C0 bus, for the other devices on it (GT911 touch, issue 023).
    pub fn bus(&mut self) -> &mut I2cDriver<'static> {
        &mut self.i2c
    }

    /// Reads the time (UTC).
    ///
    /// # Errors
    /// I2C error, VL flag set, bad register or clock never set.
    pub fn read(&mut self) -> RtcResult<DateTime> {
        let mut regs = [0u8; 7];
        self.i2c
            .write_read(bsp::RTC_ADDR, &[REG_SECONDS], &mut regs, ticks())?;
        Ok(clock::decode(regs)?)
    }

    /// Writes the time (UTC) and clears the VL flag.
    ///
    /// # Errors
    /// I2C error, or a time outside 2000-2099.
    pub fn write(&mut self, utc: DateTime) -> RtcResult<()> {
        let [a, b, c, d, e, f, g] = clock::encode(utc).ok_or("time out of the RTC range")?;
        self.i2c
            .write(bsp::RTC_ADDR, &[REG_SECONDS, a, b, c, d, e, f, g], ticks())?;
        Ok(())
    }
}

/// Starts SNTP (pool.ntp.org) and waits up to `timeout` for the first sync.
/// Returns UTC now, or `None` when there is no sync.
#[must_use]
pub fn sntp_now(timeout: Duration) -> Option<DateTime> {
    let sntp = EspSntp::new_default().ok()?;
    let start = Instant::now();
    while sntp.get_sync_status() != SyncStatus::Completed {
        if start.elapsed() >= timeout {
            return None;
        }
        FreeRtos::delay_ms(100);
    }
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    clock::from_unix(secs)
}
