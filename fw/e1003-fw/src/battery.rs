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

/// The voltage at the ADC pin in mV. The divider is on only during the read, also when the
/// read fails. `None` when any step fails.
pub fn sample_pin_mv<S: Sense>(sense: &mut S) -> Option<u16> {
    sense.set_divider(true).ok()?;
    sense.settle();
    let reading = sense.read_pin_mv();
    let off = sense.set_divider(false);
    reading.ok().filter(|_| off.is_ok())
}

/// Samples the pin only when the ADC unit and channel exist. The firmware must create the
/// driver and the channel before this call.
#[must_use]
pub fn sample_pin_mv_when_adc_ready<S: Sense>(adc_ready: bool, sense: &mut S) -> Option<u16> {
    if adc_ready {
        sample_pin_mv(sense)
    } else {
        None
    }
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
        assert_eq!(mock.calls, ["on", "settle", "read", "off"]);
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

    #[test]
    fn sample_before_adc_ready_skips_the_divider_and_read() {
        let mut mock = Mock {
            reading: Some(1900),
            ..Mock::default()
        };
        assert_eq!(sample_pin_mv_when_adc_ready(false, &mut mock), None);
        assert!(mock.calls.is_empty());
    }
}
