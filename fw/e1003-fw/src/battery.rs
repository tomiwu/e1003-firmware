//! Battery sense sequence (issue 84). The divider enable goes high, the ADC reads the pin and
//! the enable goes low again. This file has no board types, so the host can test it with
//! `rustc --test`. The ADC adapter is in `adc.rs`. The conversion to a percent is in core.

/// The sense hardware failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SenseError;

/// The battery sense hardware.
pub trait Sense {
    /// Drives the divider enable pin.
    fn set_divider(&mut self, on: bool) -> Result<(), SenseError>;
    /// Waits until the divider voltage is stable.
    fn settle(&mut self);
    /// Reads the voltage at the ADC pin, in mV.
    fn read_pin_mv(&mut self) -> Result<u16, SenseError>;
}

/// Must match `e1003_core::status::BATTERY_SAMPLE_COUNT`. This module is host-tested without
/// the core crate (see `scripts/test-fw-host.sh`).
pub const SAMPLE_COUNT: usize = 8;

/// The voltage at the ADC pin in mV. The divider is on only during the read, also when the
/// read fails. `None` when any step fails. Takes [`SAMPLE_COUNT`] samples and returns the
/// median.
pub fn sample_pin_mv<S: Sense>(sense: &mut S) -> Option<u16> {
    sense.set_divider(true).ok()?;
    sense.settle();
    let mut samples = [0u16; SAMPLE_COUNT];
    let mut complete = true;
    for sample in &mut samples {
        match sense.read_pin_mv() {
            Ok(v) => *sample = v,
            Err(SenseError) => {
                complete = false;
                break;
            }
        }
    }
    let off = sense.set_divider(false);
    if !complete || off.is_err() {
        return None;
    }
    Some(median_pin_mv(samples))
}

fn median_pin_mv(mut samples: [u16; SAMPLE_COUNT]) -> u16 {
    samples.sort_unstable();
    let [_, _, _, lo, hi, _, _, _] = samples;
    u16::try_from(u32::midpoint(u32::from(lo), u32::from(hi))).unwrap_or(lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        reading: Option<u16>,
        enable_fails: bool,
        calls: Vec<&'static str>,
    }

    impl Sense for Mock {
        fn set_divider(&mut self, on: bool) -> Result<(), SenseError> {
            self.calls.push(if on { "on" } else { "off" });
            if self.enable_fails {
                Err(SenseError)
            } else {
                Ok(())
            }
        }
        fn settle(&mut self) {
            self.calls.push("settle");
        }
        fn read_pin_mv(&mut self) -> Result<u16, SenseError> {
            self.calls.push("read");
            self.reading.ok_or(SenseError)
        }
    }

    #[test]
    fn divider_is_on_only_during_the_read() {
        let mut mock = Mock {
            reading: Some(1900),
            ..Mock::default()
        };
        assert_eq!(sample_pin_mv(&mut mock), Some(1900));
        assert_eq!(
            mock.calls,
            [
                "on", "settle", "read", "read", "read", "read", "read", "read", "read", "read",
                "off"
            ]
        );
    }

    #[test]
    fn median_of_eight_reads() {
        struct Varying {
            inner: Mock,
            n: u8,
            seq: [u16; SAMPLE_COUNT],
        }
        impl Sense for Varying {
            fn set_divider(&mut self, on: bool) -> Result<(), SenseError> {
                self.inner.set_divider(on)
            }
            fn settle(&mut self) {
                self.inner.settle();
            }
            fn read_pin_mv(&mut self) -> Result<u16, SenseError> {
                let v = self.seq[usize::from(self.n)];
                self.n += 1;
                self.inner.calls.push("read");
                Ok(v)
            }
        }
        let mut varying = Varying {
            inner: Mock::default(),
            n: 0,
            seq: [100, 50, 200, 150, 180, 120, 160, 140],
        };
        assert_eq!(sample_pin_mv(&mut varying), Some(145));
    }

    #[test]
    fn failed_read_gives_none_and_turns_the_divider_off() {
        let mut mock = Mock::default();
        assert_eq!(sample_pin_mv(&mut mock), None);
        assert_eq!(mock.calls, ["on", "settle", "read", "off"]);
    }

    #[test]
    fn failed_enable_gives_none_without_a_read() {
        let mut mock = Mock {
            reading: Some(1900),
            enable_fails: true,
            ..Mock::default()
        };
        assert_eq!(sample_pin_mv(&mut mock), None);
        assert_eq!(mock.calls, ["on"]);
    }
}
