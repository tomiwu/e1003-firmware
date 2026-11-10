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
    /// Expected start of a waveform after a display command, in milliseconds. A later start
    /// is not an error. The caller uses this limit to log a warning
    /// (see [`LutTiming::started_late`]).
    pub start_ms: u32,
    /// Longest wait for the LUT engine to start a waveform after a display command, in
    /// milliseconds. The driver polls every millisecond. The reference driver does not wait
    /// for the start, so a start that the driver does not see is not an error.
    pub start_max_ms: u32,
    /// Wait after the waveform end, before the caller may sleep or cut the power, in
    /// milliseconds.
    pub margin_ms: u32,
}

/// When the LUT engine was busy after a display command. The times count the driver delays
/// from the end of the display command. They do not count the time of the SPI frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LutTiming {
    /// First poll that read a busy engine, in milliseconds. `None` when no poll in
    /// [`Timeouts::start_max_ms`] read a busy engine.
    pub busy_from_ms: Option<u32>,
    /// First poll that read an idle engine after the busy phase, in milliseconds.
    pub busy_to_ms: u32,
}

impl LutTiming {
    /// True when the engine did not get busy before `limit_ms`, or did not get busy at all.
    #[must_use]
    pub fn started_late(&self, limit_ms: u32) -> bool {
        self.busy_from_ms.is_none_or(|from| from >= limit_ms)
    }
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            hrdy_ms: 3000,
            lut_ms: 30_000,
            poll_ms: 10,
            start_ms: 100,
            start_max_ms: 1000,
            margin_ms: 50,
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
    /// Waits for a waveform after a display command.
    ///
    /// The function polls `LUTAFSR` every millisecond until it is not 0 (at most
    /// [`Timeouts::start_max_ms`]). Then it polls every [`Timeouts::poll_ms`] until it is 0 (at
    /// most [`Timeouts::lut_ms`]). Then it waits [`Timeouts::margin_ms`]. A read of 0 at the
    /// start does not end the wait: the engine can set its busy flags a short time after the
    /// command. The result has the measured start and end times. A start after
    /// [`Timeouts::start_ms`] is not an error. An engine that is not busy within `start_max_ms`
    /// gives `busy_from_ms: None`. The caller logs a warning for both cases.
    ///
    /// # Errors
    /// [`Error::LutBusyTimeout`] after `lut_ms`, [`Error::Transport`] on a transport fault.
    pub fn wait_display_done(&mut self) -> DriverResult<LutTiming, SPI, CS> {
        let busy_from_ms = self.wait_lut_start()?;
        let busy_to_ms =
            self.wait_lut_idle_from(busy_from_ms.unwrap_or(self.timeouts.start_max_ms))?;
        self.transport.delay_ms(self.timeouts.margin_ms);
        Ok(LutTiming {
            busy_from_ms,
            busy_to_ms,
        })
    }

    fn wait_lut_start(&mut self) -> DriverResult<Option<u32>, SPI, CS> {
        for waited in 0..self.timeouts.start_max_ms {
            if self.read_reg(REG_LUTAFSR)? != 0 {
                return Ok(Some(waited));
            }
            self.transport.delay_ms(1);
        }
        Ok(None)
    }

    /// Polls `LUTAFSR` every `poll_ms` until it is 0. `start` is the time in milliseconds
    /// at the first poll. Returns the time at the poll that read 0.
    fn wait_lut_idle_from(&mut self, start: u32) -> DriverResult<u32, SPI, CS> {
        let t = self.timeouts;
        let mut at = start;
        for _ in 0..t.lut_polls() {
            if self.read_reg(REG_LUTAFSR)? == 0 {
                return Ok(at);
            }
            self.transport.delay_ms(t.poll_ms);
            at = at.saturating_add(t.poll_ms);
        }
        Err(Error::LutBusyTimeout {
            waited_ms: t.lut_ms,
        })
    }

    /// Ends an update: waits until the LUT engine is idle, then sends `SLEEP`.
    /// Call [`Self::wait_display_done`] after the display command, before this function.
    ///
    /// # Errors
    /// [`Error::LutBusyTimeout`] after `lut_ms`, [`Error::Transport`] on a transport fault;
    /// `SLEEP` is not sent after an error.
    pub fn finish(&mut self) -> DriverResult<(), SPI, CS> {
        self.wait_lut_idle_from(0)?;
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
            start_ms: 5,
            start_max_ms: 40,
            margin_ms: 20,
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
        assert_eq!((t.start_ms, t.start_max_ms, t.margin_ms), (100, 1000, 50));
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
    fn wait_display_done_waits_for_the_start_then_the_end() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0, 3, 3, 0]);
        let timing = driver(&bus, short()).wait_display_done().unwrap();
        assert_eq!(
            timing,
            LutTiming {
                busy_from_ms: Some(2),
                busy_to_ms: 12
            }
        );
        assert!(!timing.started_late(5));
        let expected: Vec<Event> = [0, 0, 3, 3, 0].into_iter().flat_map(lut_poll).collect();
        assert_eq!(bus.events(), expected);
        assert!(!bus.events().contains(&Event::Cmd(CMD_SLEEP)));
        assert_eq!(bus.delayed_ns(), (2 + 10 + 20) * 1_000_000);
    }

    #[test]
    fn engine_that_never_starts_is_reported_not_an_error() {
        let bus = RecordingBus::new();
        let timing = driver(&bus, short()).wait_display_done().unwrap();
        assert_eq!(
            timing,
            LutTiming {
                busy_from_ms: None,
                busy_to_ms: 40
            }
        );
        assert!(timing.started_late(5));
        assert!(!bus.events().contains(&Event::Cmd(CMD_SLEEP)));
        assert_eq!(bus.delayed_ns(), (40 + 20) * 1_000_000);
    }

    #[test]
    fn late_start_after_300_ms_is_measured_not_an_error() {
        let bus = RecordingBus::new();
        let mut reads = vec![0_u16; 300];
        reads.extend([2, 2, 2, 0]);
        bus.script_reads(&reads);
        let timeouts = Timeouts {
            start_max_ms: 1000,
            ..short()
        };
        let timing = driver(&bus, timeouts).wait_display_done().unwrap();
        assert_eq!(
            timing,
            LutTiming {
                busy_from_ms: Some(300),
                busy_to_ms: 320
            }
        );
        assert!(timing.started_late(100));
        assert!(!timing.started_late(301));
        assert_eq!(bus.delayed_ns(), (300 + 20 + 20) * 1_000_000);
    }

    #[test]
    fn busy_that_never_clears_after_a_late_start_times_out() {
        let bus = RecordingBus::new();
        let mut reads = vec![0_u16; 30];
        reads.extend([1; 20]);
        bus.script_reads(&reads);
        let err = driver(&bus, short()).wait_display_done().unwrap_err();
        assert_eq!(err, Error::LutBusyTimeout { waited_ms: 100 });
    }

    #[test]
    fn lut_busy_forever_times_out_after_lut_ms() {
        let bus = RecordingBus::new();
        bus.script_reads(&[1; 20]);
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
        bus.script_reads(&[1; 20]);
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
