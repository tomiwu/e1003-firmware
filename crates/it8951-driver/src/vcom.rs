//! VCOM read, guarded VCOM write and forced temperature.
//!
//! `init()` never writes VCOM (ADR 0002). A write needs the [`Confirm::Yes`] token and is
//! checked by a read back.
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiBus;

use crate::driver::{DriverResult, Error, It8951};

/// Command: read or write VCOM (`VCOM`). Argument 0 reads, 1 writes.
pub const CMD_VCOM: u16 = 0x0039;
/// Command: force the temperature (`FORCE_SET_TEMP`). Argument 1 sets it.
pub const CMD_FORCE_TEMP: u16 = 0x0040;
/// Argument of a read.
const ARG_READ: u16 = 0x0000;
/// Argument of a write or set.
const ARG_WRITE: u16 = 0x0001;

/// The token that a VCOM write needs. The caller writes `Confirm::Yes` on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    /// The caller confirms the VCOM write.
    Yes,
}

impl<SPI, CS, HRDY, D> It8951<SPI, CS, HRDY, D>
where
    SPI: SpiBus,
    CS: OutputPin,
    HRDY: InputPin<Error = CS::Error>,
    D: DelayNs,
{
    /// Reads VCOM in mV (as a positive number, the panel value is negative).
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault.
    pub fn vcom_read(&mut self) -> DriverResult<u16, SPI, CS> {
        self.transport.write_cmd(CMD_VCOM)?;
        self.transport.write_word(ARG_READ)?;
        Ok(self.transport.read_word()?)
    }

    /// Writes VCOM in mV, then reads it back.
    ///
    /// # Errors
    /// [`Error::VcomMismatch`] when the read back is different,
    /// [`Error::Transport`] on a transport fault.
    pub fn vcom_write(&mut self, mv: u16, confirm: Confirm) -> DriverResult<(), SPI, CS> {
        let Confirm::Yes = confirm;
        self.transport.write_cmd(CMD_VCOM)?;
        self.transport.write_word(ARG_WRITE)?;
        self.transport.write_word(mv)?;
        let read = self.vcom_read()?;
        if read == mv {
            Ok(())
        } else {
            Err(Error::VcomMismatch { wrote: mv, read })
        }
    }

    /// Forces the temperature in degrees Celsius that the LUT engine uses.
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault.
    pub fn temp_force(&mut self, celsius: i8) -> DriverResult<(), SPI, CS> {
        self.transport.write_cmd(CMD_FORCE_TEMP)?;
        self.transport.write_word(ARG_WRITE)?;
        Ok(self
            .transport
            .write_word(i16::from(celsius).cast_unsigned())?)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::testing::{Event, MockError, RecordingBus};
    use crate::transport::{self, Transport};
    use std::string::ToString;
    use std::vec;

    fn driver(
        bus: &RecordingBus,
    ) -> It8951<
        crate::testing::BusSpi<'_>,
        crate::testing::BusCs<'_>,
        crate::testing::BusHrdy<'_>,
        crate::testing::BusDelay<'_>,
    > {
        It8951::new(Transport::new(
            bus.spi(),
            bus.cs(),
            bus.hrdy(),
            bus.delay(),
            5,
        ))
    }

    #[test]
    fn vcom_read_golden() {
        let bus = RecordingBus::new();
        bus.script_reads(&[1530]);
        assert_eq!(driver(&bus).vcom_read().unwrap(), 1530);
        assert_eq!(
            bus.events(),
            vec![
                Event::Cmd(0x0039),
                Event::Write(vec![0x0000]),
                Event::Read(vec![1530])
            ]
        );
    }

    #[test]
    fn vcom_write_golden_with_read_back() {
        let bus = RecordingBus::new();
        bus.script_reads(&[1480]);
        driver(&bus).vcom_write(1480, Confirm::Yes).unwrap();
        assert_eq!(
            bus.events(),
            vec![
                Event::Cmd(0x0039),
                Event::Write(vec![0x0001]),
                Event::Write(vec![1480]),
                Event::Cmd(0x0039),
                Event::Write(vec![0x0000]),
                Event::Read(vec![1480]),
            ]
        );
    }

    #[test]
    fn vcom_write_mismatch_is_an_error() {
        let bus = RecordingBus::new();
        bus.script_reads(&[1500]);
        let err = driver(&bus).vcom_write(1480, Confirm::Yes).unwrap_err();
        assert_eq!(
            err,
            Error::VcomMismatch {
                wrote: 1480,
                read: 1500
            }
        );
        assert_eq!(err.to_string(), "VCOM read back 1500 mV, wrote 1480 mV");
    }

    #[test]
    fn vcom_write_stops_on_a_transport_fault() {
        let bus = RecordingBus::new();
        bus.fail_spi(true);
        let err = driver(&bus).vcom_write(1480, Confirm::Yes).unwrap_err();
        assert_eq!(err, Error::Transport(transport::Error::Spi(MockError)));
    }

    #[test]
    fn temp_force_golden_with_negative_value() {
        let bus = RecordingBus::new();
        let mut d = driver(&bus);
        d.temp_force(25).unwrap();
        d.temp_force(-5).unwrap();
        assert_eq!(
            bus.events(),
            vec![
                Event::Cmd(0x0040),
                Event::Write(vec![0x0001]),
                Event::Write(vec![25]),
                Event::Cmd(0x0040),
                Event::Write(vec![0x0001]),
                Event::Write(vec![0xFFFB]),
            ]
        );
    }

    #[test]
    fn init_never_writes_vcom_or_temperature() {
        let bus = RecordingBus::new();
        let mut words = [0_u16; crate::driver::DEV_INFO_WORDS];
        words[0] = 1872;
        words[1] = 1404;
        bus.script_reads(&words);
        driver(&bus).init().unwrap();
        let events = bus.events();
        assert!(!events.contains(&Event::Cmd(CMD_VCOM)));
        assert!(!events.contains(&Event::Cmd(CMD_FORCE_TEMP)));
    }
}
