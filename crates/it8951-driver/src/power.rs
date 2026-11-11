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
//! driver.wait_display_done().unwrap();
//! driver.finish().unwrap(); // Sends SLEEP after the display wait.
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
    /// Longest wait for the panel and LUT after a display command, in milliseconds.
    pub lut_ms: u32,
    /// Poll period of the display wait after the update has started, in milliseconds.
    pub poll_ms: u32,
    /// Expected start of a waveform after a display command, in milliseconds. A later start
    /// is not an error. The caller uses this limit to log a warning
    /// (see [`LutTiming::started_late`]).
    pub start_ms: u32,
    /// Longest wait for HRDY low or a non-zero `LUTAFSR` after a display command, in
    /// milliseconds. The driver uses a 1 ms poll step until then. A sign that the driver does
    /// not see is not an error.
    pub start_max_ms: u32,
    /// Wait after the waveform end, before the caller may sleep or cut the power, in
    /// milliseconds.
    pub margin_ms: u32,
}

/// When the panel or LUT was busy after a display command. The times count the driver delays
/// from the end of the display command. They do not count the time of the SPI frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LutTiming {
    /// First poll that saw HRDY low or a non-zero `LUTAFSR`, in milliseconds. `None` when
    /// neither appeared before [`Timeouts::start_max_ms`].
    pub busy_from_ms: Option<u32>,
    /// First poll that saw HRDY high and `LUTAFSR` 0 after a busy phase, in milliseconds.
    pub busy_to_ms: u32,
}

impl LutTiming {
    /// True when the first busy sign (HRDY low or non-zero `LUTAFSR`) was at or after `limit_ms`.
    #[must_use]
    pub fn started_late(&self, limit_ms: u32) -> bool {
        self.busy_from_ms.is_some_and(|from| from >= limit_ms)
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
    /// Number of `poll_ms` steps that fit in `lut_ms`, at least 1.
    #[must_use]
    pub fn lut_polls(&self) -> u32 {
        self.lut_ms
            .checked_div(self.poll_ms)
            .unwrap_or(self.lut_ms)
            .max(1)
    }

    /// Poll interval for [`It8951::wait_display_done`]: 1 ms before the first busy sign,
    /// then `poll_ms`.
    #[must_use]
    fn wait_step_ms(self, busy_from_ms: Option<u32>, at_ms: u32) -> u32 {
        if busy_from_ms.is_none() && at_ms < self.start_max_ms {
            1
        } else {
            self.poll_ms
        }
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
    /// The function polls HRDY and `LUTAFSR` (at most [`Timeouts::lut_ms`]). HRDY low means the
    /// panel is updating. When HRDY is high, a non-zero `LUTAFSR` also means the LUT engine is
    /// busy. Before the first busy sign the driver uses a 1 ms step (up to
    /// [`Timeouts::start_max_ms`]). After that it uses [`Timeouts::poll_ms`]. It ends when HRDY
    /// is high and `LUTAFSR` is 0 after a busy phase, or when both stay idle past
    /// `start_max_ms`. Then it waits [`Timeouts::margin_ms`]. A start after
    /// [`Timeouts::start_ms`] is not an error. The caller logs a warning for a late LUT start
    /// only.
    ///
    /// # Errors
    /// [`Error::LutBusyTimeout`] after `lut_ms`, [`Error::Transport`] on a transport fault.
    pub fn wait_display_done(&mut self) -> DriverResult<LutTiming, SPI, CS> {
        let t = self.timeouts;
        let mut busy_from_ms: Option<u32> = None;
        let mut at_ms = 0u32;
        while at_ms <= t.lut_ms {
            let hrdy_high = self.transport.hrdy_is_high()?;
            let in_progress = self.refresh_in_progress(hrdy_high)?;
            if in_progress {
                busy_from_ms.get_or_insert(at_ms);
            } else if busy_from_ms.is_some() || at_ms >= t.start_max_ms {
                self.transport.delay_ms(t.margin_ms);
                return Ok(LutTiming {
                    busy_from_ms,
                    busy_to_ms: at_ms,
                });
            }
            let step_ms = t.wait_step_ms(busy_from_ms, at_ms);
            self.transport.delay_ms(step_ms);
            at_ms = at_ms.saturating_add(step_ms);
        }
        Err(Error::LutBusyTimeout {
            waited_ms: t.lut_ms,
        })
    }

    /// `true` when HRDY is low (panel update) or `LUTAFSR` is non-zero.
    fn refresh_in_progress(&mut self, hrdy_high: bool) -> DriverResult<bool, SPI, CS> {
        if hrdy_high {
            Ok(self.read_reg(REG_LUTAFSR)? != 0)
        } else {
            Ok(true)
        }
    }

    /// Ends an update and sends `SLEEP`. Call [`Self::wait_display_done`] after each display
    /// command first.
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault; `SLEEP` is not sent after an error.
    pub fn finish(&mut self) -> DriverResult<(), SPI, CS> {
        self.sleep()
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::driver::CMD_SLEEP;
    use crate::testing::{BusCs, BusDelay, BusHrdy, BusSpi, Event, MockError, RecordingBus};
    use crate::transport::Transport;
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
                busy_to_ms: 22
            }
        );
        assert!(!timing.started_late(5));
        let expected: Vec<Event> = [0, 0, 3, 3, 0].into_iter().flat_map(lut_poll).collect();
        assert_eq!(bus.events(), expected);
        assert!(!bus.events().contains(&Event::Cmd(CMD_SLEEP)));
        assert_eq!(bus.delayed_ns(), (2 + 20 + 20) * 1_000_000);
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
        assert!(!timing.started_late(5));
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
            lut_ms: 2000,
            ..short()
        };
        let timing = driver(&bus, timeouts).wait_display_done().unwrap();
        assert_eq!(
            timing,
            LutTiming {
                busy_from_ms: Some(300),
                busy_to_ms: 330
            }
        );
        assert!(timing.started_late(100));
        assert!(!timing.started_late(301));
        assert_eq!(bus.delayed_ns(), (300 + 30 + 20) * 1_000_000);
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
        assert_eq!(bus.delayed_ns(), 110_000_000);
    }

    #[test]
    fn finish_sends_sleep() {
        let bus = RecordingBus::new();
        driver(&bus, short()).finish().unwrap();
        assert_eq!(bus.events(), vec![Event::Cmd(CMD_SLEEP)]);
    }

    #[test]
    fn hrdy_low_waits_when_lut_stays_idle() {
        let bus = RecordingBus::new();
        bus.script_hrdy(&[false; 20]);
        let timeouts = Timeouts {
            lut_ms: 500,
            ..short()
        };
        let timing = driver(&bus, timeouts).wait_display_done().unwrap();
        assert_eq!(timing.busy_from_ms, Some(0));
        assert_eq!(timing.busy_to_ms, 200);
        assert!(!timing.started_late(5));
    }

    #[test]
    fn lut_busy_error_differs_from_lut_busy_timeout() {
        let bus = RecordingBus::new();
        bus.set_hrdy_default(false);
        let err = driver(&bus, short()).wait_display_done().unwrap_err();
        assert_eq!(err, Error::LutBusyTimeout { waited_ms: 100 });
        assert_ne!(
            Error::<MockError, MockError>::LutBusy,
            Error::LutBusyTimeout { waited_ms: 0 }
        );
    }
}
