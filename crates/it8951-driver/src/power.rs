//! Time-outs, the wait for the end of a display update, and the power-down sequence.
//!
//! # Example
//! The example uses the recording mock (feature `mock`).
//! ```
//! use it8951_driver::driver::It8951;
//! use it8951_driver::power::Timeouts;
//! use it8951_driver::testing::RecordingBus;
//! use it8951_driver::transport::Transport;
//!
//! let bus = RecordingBus::new();
//! bus.script_reads(&[1, 0]); // LUT engine busy once, then idle.
//! let transport = Transport::new(bus.spi(), bus.cs(), bus.hrdy(), bus.delay(), 5);
//! let mut driver = It8951::with_timeouts(transport, Timeouts::default());
//! driver.finish().unwrap(); // Waits for the update, then sends SLEEP.
//! ```
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiBus;

use crate::driver::{DriverResult, Error, It8951};
use crate::image::REG_LUTAFSR;

/// The time-outs of the driver stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    /// Longest wait for HRDY high after a reset, in milliseconds.
    pub hrdy_ms: u32,
    /// Longest wait for the LUT engine after a display command, in milliseconds.
    pub lut_ms: u32,
    /// Poll period of the LUT engine wait, in milliseconds.
    pub poll_ms: u32,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            hrdy_ms: 3000,
            lut_ms: 30_000,
            poll_ms: 10,
        }
    }
}

impl Timeouts {
    /// Number of LUT polls: `lut_ms / poll_ms`, at least 1.
    #[must_use]
    pub fn lut_polls(&self) -> u32 {
        self.lut_ms
            .checked_div(self.poll_ms)
            .unwrap_or(self.lut_ms)
            .max(1)
    }
}

impl<SPI, CS, HRDY, D> It8951<SPI, CS, HRDY, D>
where
    SPI: SpiBus,
    CS: OutputPin,
    HRDY: InputPin<Error = CS::Error>,
    D: DelayNs,
{
    /// Polls the LUT engine register (`LUTAFSR`) every `poll_ms` until it is 0.
    ///
    /// # Errors
    /// [`Error::LutBusyTimeout`] after `lut_ms`, [`Error::Transport`] on a transport fault.
    pub fn wait_display_done(&mut self) -> DriverResult<(), SPI, CS> {
        let t = self.timeouts;
        for _ in 0..t.lut_polls() {
            if self.read_reg(REG_LUTAFSR)? == 0 {
                return Ok(());
            }
            self.transport.delay_ms(t.poll_ms);
        }
        Err(Error::LutBusyTimeout {
            waited_ms: t.lut_ms,
        })
    }

    /// Ends an update: waits for the display, then sends `SLEEP`.
    ///
    /// # Errors
    /// The errors of [`Self::wait_display_done`]; `SLEEP` is not sent after an error.
    pub fn finish(&mut self) -> DriverResult<(), SPI, CS> {
        self.wait_display_done()?;
        self.sleep()
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::driver::CMD_SLEEP;
    use crate::testing::{BusCs, BusDelay, BusHrdy, BusSpi, Event, MockError, RecordingBus};
    use crate::transport::{self, Transport};
    use std::string::ToString;
    use std::vec;
    use std::vec::Vec;

    type Drv<'a> = It8951<BusSpi<'a>, BusCs<'a>, BusHrdy<'a>, BusDelay<'a>>;

    fn driver(bus: &RecordingBus, timeouts: Timeouts) -> Drv<'_> {
        let t = Transport::new(bus.spi(), bus.cs(), bus.hrdy(), bus.delay(), 5);
        It8951::with_timeouts(t, timeouts)
    }

    fn short() -> Timeouts {
        Timeouts {
            hrdy_ms: 50,
            lut_ms: 100,
            poll_ms: 10,
        }
    }

    fn lut_poll(value: u16) -> Vec<Event> {
        vec![
            Event::Cmd(0x0010),
            Event::Write(vec![0x1224]),
            Event::Read(vec![value]),
        ]
    }

    #[test]
    fn defaults_match_the_issue() {
        let t = Timeouts::default();
        assert_eq!((t.hrdy_ms, t.lut_ms, t.poll_ms), (3000, 30_000, 10));
        assert_eq!(t.lut_polls(), 3000);
        let bus = RecordingBus::new();
        let t5 = Transport::new(bus.spi(), bus.cs(), bus.hrdy(), bus.delay(), 5);
        assert_eq!(It8951::new(t5).timeouts(), t);
    }

    #[test]
    fn lut_polls_handles_zero_poll() {
        let t = Timeouts {
            poll_ms: 0,
            ..short()
        };
        assert_eq!(t.lut_polls(), 100);
        let t = Timeouts {
            lut_ms: 0,
            ..short()
        };
        assert_eq!(t.lut_polls(), 1);
    }

    #[test]
    fn wait_display_done_polls_until_idle() {
        let bus = RecordingBus::new();
        bus.script_reads(&[2, 1, 0]);
        driver(&bus, short()).wait_display_done().unwrap();
        let expected: Vec<Event> = [lut_poll(2), lut_poll(1), lut_poll(0)].concat();
        assert_eq!(bus.events(), expected);
        assert_eq!(bus.delayed_ns(), 20_000_000);
    }

    #[test]
    fn lut_busy_forever_times_out_after_lut_ms() {
        let bus = RecordingBus::new();
        bus.script_reads(&[1; 10]);
        let err = driver(&bus, short()).wait_display_done().unwrap_err();
        assert_eq!(err, Error::LutBusyTimeout { waited_ms: 100 });
        assert_eq!(err.to_string(), "display not done after 100 ms");
        assert_eq!(bus.delayed_ns(), 100_000_000);
    }

    #[test]
    fn finish_waits_then_sleeps() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0]);
        driver(&bus, short()).finish().unwrap();
        let expected: Vec<Event> = [lut_poll(0), vec![Event::Cmd(CMD_SLEEP)]].concat();
        assert_eq!(bus.events(), expected);
    }

    #[test]
    fn finish_does_not_sleep_after_a_timeout() {
        let bus = RecordingBus::new();
        bus.script_reads(&[1; 10]);
        let err = driver(&bus, short()).finish().unwrap_err();
        assert_eq!(err, Error::LutBusyTimeout { waited_ms: 100 });
        assert!(!bus.events().contains(&Event::Cmd(CMD_SLEEP)));
    }

    #[test]
    fn each_stage_has_its_own_timeout_error() {
        let bus = RecordingBus::new();
        bus.set_hrdy_default(false);
        let err = driver(&bus, short()).wait_display_done().unwrap_err();
        let hrdy: Error<MockError, MockError> = Error::Transport(transport::Error::BusyTimeout {
            stage: transport::Stage::Preamble,
        });
        assert_eq!(err, hrdy);
        assert_ne!(
            Error::<MockError, MockError>::LutBusy,
            Error::LutBusyTimeout { waited_ms: 0 }
        );
    }
}
