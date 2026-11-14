//! The IT8951 driver: reset, power states, device info and register access.
//!
//! Command codes and register addresses follow the public Waveshare demo (MIT notice in
//! `THIRD_PARTY.md`).
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiBus;

use crate::power::Timeouts;
use crate::transport::{self, Transport};

/// Command: leave standby and sleep, run the system (`SYS_RUN`).
pub const CMD_SYS_RUN: u16 = 0x0001;
/// Command: go to standby (`STANDBY`).
pub const CMD_STANDBY: u16 = 0x0002;
/// Command: go to sleep (`SLEEP`).
pub const CMD_SLEEP: u16 = 0x0003;
/// Command: read one register (`REG_RD`). The address follows as a data word.
pub const CMD_REG_RD: u16 = 0x0010;
/// Command: write one register (`REG_WR`). The address and the value follow as data words.
pub const CMD_REG_WR: u16 = 0x0011;
/// Command: read the device information (`GET_DEV_INFO`). The answer has 20 words.
pub const CMD_GET_DEV_INFO: u16 = 0x0302;

/// Register: I80 packed-mode control (`I80CPCR`). The value 1 turns packed mode on.
pub const REG_I80CPCR: u16 = 0x0004;

/// Number of words in the device information answer.
pub const DEV_INFO_WORDS: usize = 20;
/// Longest valid panel side in pixels.
pub const MAX_SIDE: u16 = 10_000;
/// Time in milliseconds that RST stays low during a reset.
pub const RESET_LOW_MS: u32 = 10;
/// Time in milliseconds that the controller needs after RST high to load its own firmware
/// and waveform data. No command goes out before this time has passed.
pub const RESET_SETTLE_MS: u32 = 1500;
/// Temperature in degrees Celsius that `init` forces for the LUT engine.
pub const DEFAULT_TEMP_C: i8 = 14;

/// Driver errors. `SE` is the SPI error and `PE` is the pin error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error<SE, PE> {
    /// The transport failed.
    Transport(transport::Error<SE, PE>),
    /// The controller sent a panel size that is zero or too large.
    BadDevInfo {
        /// Panel width from the answer.
        width: u16,
        /// Panel height from the answer.
        height: u16,
    },
    /// The area is not valid.
    Area(crate::AreaError),
    /// The source buffer is too short for the area.
    BadSource,
    /// The chunk size is zero, odd or larger than the chunk buffer.
    BadChunk,
    /// The LUT engine stayed busy before an image load.
    LutBusy,
    /// The LUT engine stayed busy after a display command for the whole LUT time-out.
    LutBusyTimeout {
        /// The time-out in milliseconds.
        waited_ms: u32,
    },
    /// The VCOM read back after a write is not the written value.
    VcomMismatch {
        /// The written value in mV.
        wrote: u16,
        /// The value read back in mV.
        read: u16,
    },
}

impl<SE, PE> From<crate::AreaError> for Error<SE, PE> {
    fn from(error: crate::AreaError) -> Self {
        Self::Area(error)
    }
}

impl<SE, PE> From<transport::Error<SE, PE>> for Error<SE, PE> {
    fn from(error: transport::Error<SE, PE>) -> Self {
        Self::Transport(error)
    }
}

impl<SE, PE> core::fmt::Display for Error<SE, PE> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Transport(inner) => inner.fmt(f),
            Self::BadDevInfo { .. } => f.write_str("device info has a bad panel size"),
            Self::Area(inner) => inner.fmt(f),
            Self::BadSource => f.write_str("source buffer is too short"),
            Self::BadChunk => f.write_str("chunk size is not valid"),
            Self::LutBusy => f.write_str("LUT engine stays busy"),
            Self::LutBusyTimeout { waited_ms } => {
                write!(f, "display not done after {waited_ms} ms")
            }
            Self::VcomMismatch { wrote, read } => {
                write!(f, "VCOM read back {read} mV, wrote {wrote} mV")
            }
        }
    }
}

impl<SE: core::fmt::Debug, PE: core::fmt::Debug> core::error::Error for Error<SE, PE> {}

/// Result of a driver call.
pub type DriverResult<T, SPI, CS> = Result<
    T,
    Error<
        <SPI as embedded_hal::spi::ErrorType>::Error,
        <CS as embedded_hal::digital::ErrorType>::Error,
    >,
>;

/// The device information of the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DevInfo {
    /// Panel width in pixels.
    pub width: u16,
    /// Panel height in pixels.
    pub height: u16,
    /// Address of the image buffer in controller memory.
    pub img_buf_addr: u32,
    /// Firmware version text. The bytes are in wire order, padded with zero bytes.
    pub fw: [u8; 16],
    /// LUT version text. The bytes are in wire order, padded with zero bytes.
    pub lut: [u8; 16],
}

impl DevInfo {
    /// Decodes the 20 answer words and checks the panel size.
    ///
    /// Word 0 is the width. Word 1 is the height. Words 2 and 3 are the low and the high
    /// half of the buffer address. Words 4 to 11 are the firmware text. Words 12 to 19 are
    /// the LUT text. In each text word the first byte on the wire is the first character.
    ///
    /// # Errors
    /// [`Error::BadDevInfo`] when the width or the height is not in `1..=10000`.
    pub fn from_words<SE, PE>(words: &[u16; DEV_INFO_WORDS]) -> Result<Self, Error<SE, PE>> {
        let [width, height, addr_low, addr_high, text @ ..] = *words;
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return Err(Error::BadDevInfo { width, height });
        }
        let (fw_words, lut_words) = text.split_at(8);
        Ok(Self {
            width,
            height,
            img_buf_addr: (u32::from(addr_high) << 16) | u32::from(addr_low),
            fw: text_bytes(fw_words),
            lut: text_bytes(lut_words),
        })
    }
}

fn text_bytes(words: &[u16]) -> [u8; 16] {
    let mut out = [0_u8; 16];
    let (pairs, _) = out.as_chunks_mut::<2>();
    for (pair, word) in pairs.iter_mut().zip(words) {
        *pair = word.to_be_bytes();
    }
    out
}

/// The IT8951 driver.
#[derive(Debug)]
pub struct It8951<SPI, CS, HRDY, D> {
    pub(crate) transport: Transport<SPI, CS, HRDY, D>,
    pub(crate) timeouts: Timeouts,
    /// The value of `UP1SR+2` that each load writes (issue 268, see [`crate::up1sr`]).
    pub(crate) up1sr_high: u16,
}

impl<SPI, CS, HRDY, D> It8951<SPI, CS, HRDY, D>
where
    SPI: SpiBus,
    CS: OutputPin,
    HRDY: InputPin<Error = CS::Error>,
    D: DelayNs,
{
    /// Makes a driver from a transport with the default [`Timeouts`].
    pub fn new(transport: Transport<SPI, CS, HRDY, D>) -> Self {
        Self::with_timeouts(transport, Timeouts::default())
    }

    /// Makes a driver from a transport with the given time-outs.
    pub fn with_timeouts(transport: Transport<SPI, CS, HRDY, D>, timeouts: Timeouts) -> Self {
        Self {
            transport,
            timeouts,
            up1sr_high: crate::up1sr::UP1SR_HIGH_VALUE,
        }
    }

    /// The time-outs of the driver.
    #[must_use]
    pub fn timeouts(&self) -> Timeouts {
        self.timeouts
    }

    /// Sets the settle delay of each bus frame in microseconds (see
    /// [`Transport::set_settle_us`]).
    pub fn set_bus_settle_us(&mut self, us: u32) {
        self.transport.set_settle_us(us);
    }

    /// Total settle delay of the bus since the driver was made, in microseconds.
    #[must_use]
    pub fn bus_settle_total_us(&self) -> u64 {
        self.transport.settle_total_us()
    }

    /// Gives back the transport.
    pub fn release(self) -> Transport<SPI, CS, HRDY, D> {
        self.transport
    }

    /// Resets the controller: RST low for 10 ms, RST high, waits 1500 ms for the controller
    /// to load its data, then waits for HRDY high (at most [`Timeouts::hrdy_ms`]).
    ///
    /// # Errors
    /// [`Error::Transport`] on a pin fault or when HRDY stays low.
    pub fn reset<RST, RD>(&mut self, rst: &mut RST, delay: &mut RD) -> DriverResult<(), SPI, CS>
    where
        RST: OutputPin<Error = CS::Error>,
        RD: DelayNs,
    {
        rst.set_low().map_err(transport::Error::Pin)?;
        delay.delay_ms(RESET_LOW_MS);
        rst.set_high().map_err(transport::Error::Pin)?;
        delay.delay_ms(RESET_SETTLE_MS);
        self.transport.wait_ready(self.timeouts.hrdy_ms)?;
        Ok(())
    }

    /// Sends `SYS_RUN`.
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault.
    pub fn sys_run(&mut self) -> DriverResult<(), SPI, CS> {
        Ok(self.transport.write_cmd(CMD_SYS_RUN)?)
    }

    /// Sends `STANDBY`.
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault.
    pub fn standby(&mut self) -> DriverResult<(), SPI, CS> {
        Ok(self.transport.write_cmd(CMD_STANDBY)?)
    }

    /// Sends `SLEEP`.
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault.
    pub fn sleep(&mut self) -> DriverResult<(), SPI, CS> {
        Ok(self.transport.write_cmd(CMD_SLEEP)?)
    }

    /// Reads the device information.
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault, [`Error::BadDevInfo`] on a bad size.
    pub fn dev_info(&mut self) -> DriverResult<DevInfo, SPI, CS> {
        self.transport.write_cmd(CMD_GET_DEV_INFO)?;
        let mut words = [0_u16; DEV_INFO_WORDS];
        self.transport.read_words(&mut words)?;
        DevInfo::from_words(&words)
    }

    /// Writes a register.
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault.
    pub fn write_reg(&mut self, addr: u16, value: u16) -> DriverResult<(), SPI, CS> {
        self.transport.write_cmd(CMD_REG_WR)?;
        self.transport.write_word(addr)?;
        Ok(self.transport.write_word(value)?)
    }

    /// Reads a register.
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault.
    pub fn read_reg(&mut self, addr: u16) -> DriverResult<u16, SPI, CS> {
        self.transport.write_cmd(CMD_REG_RD)?;
        self.transport.write_word(addr)?;
        Ok(self.transport.read_word()?)
    }

    /// Starts the controller: `SYS_RUN`, reads the device information, turns on packed mode
    /// and forces the temperature to [`DEFAULT_TEMP_C`]. VCOM is not written here (ADR 0002).
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault, [`Error::BadDevInfo`] on a bad size.
    pub fn init(&mut self) -> DriverResult<DevInfo, SPI, CS> {
        self.sys_run()?;
        let info = self.dev_info()?;
        self.write_reg(REG_I80CPCR, 1)?;
        self.temp_force(DEFAULT_TEMP_C)?;
        Ok(info)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::testing::{BusCs, BusDelay, BusHrdy, BusSpi, Event, MockError, RecordingBus};
    use std::string::ToString;
    use std::vec;

    type Drv<'a> = It8951<BusSpi<'a>, BusCs<'a>, BusHrdy<'a>, BusDelay<'a>>;
    type TestError = Error<MockError, MockError>;

    fn driver(bus: &RecordingBus) -> Drv<'_> {
        It8951::new(Transport::new(
            bus.spi(),
            bus.cs(),
            bus.hrdy(),
            bus.delay(),
            5,
        ))
    }

    fn info_words(width: u16, height: u16) -> [u16; DEV_INFO_WORDS] {
        let mut words = [0_u16; DEV_INFO_WORDS];
        words[0] = width;
        words[1] = height;
        words[2] = 0x3456;
        words[3] = 0x0012;
        for (i, pair) in b"FW-TEST-0001    ".chunks(2).enumerate() {
            words[4 + i] = u16::from_be_bytes([pair[0], pair[1]]);
        }
        for (i, pair) in b"M841_TFA2812\0\0\0\0".chunks(2).enumerate() {
            words[12 + i] = u16::from_be_bytes([pair[0], pair[1]]);
        }
        words
    }

    #[test]
    fn init_golden_sequence() {
        let bus = RecordingBus::new();
        bus.script_reads(&info_words(1872, 1404));
        let info = driver(&bus).init().unwrap();
        assert_eq!((info.width, info.height), (1872, 1404));
        assert_eq!(info.img_buf_addr, 0x0012_3456);
        assert_eq!(
            bus.events(),
            vec![
                Event::Cmd(0x0001),
                Event::Cmd(0x0302),
                Event::Read(info_words(1872, 1404).to_vec()),
                Event::Cmd(0x0011),
                Event::Write(vec![0x0004]),
                Event::Write(vec![0x0001]),
                Event::Cmd(0x0040),
                Event::Write(vec![0x0001]),
                Event::Write(vec![14]),
            ]
        );
    }

    #[test]
    fn lut_and_fw_text_use_wire_byte_order() {
        let info = DevInfo::from_words::<MockError, MockError>(&info_words(1872, 1404)).unwrap();
        assert_eq!(&info.lut[..12], b"M841_TFA2812");
        assert_eq!(info.lut[12..], [0, 0, 0, 0]);
        assert_eq!(&info.fw[..12], b"FW-TEST-0001");
    }

    #[test]
    fn bad_sizes_give_typed_error() {
        for (w, h) in [(0, 1404), (1872, 0), (10_001, 1404), (1872, 10_001)] {
            let bus = RecordingBus::new();
            bus.script_reads(&info_words(w, h));
            let err = driver(&bus).dev_info().unwrap_err();
            assert_eq!(
                err,
                Error::BadDevInfo {
                    width: w,
                    height: h
                }
            );
        }
        let edge = DevInfo::from_words::<MockError, MockError>(&info_words(1, 10_000)).unwrap();
        assert_eq!((edge.width, edge.height), (1, 10_000));
    }

    #[test]
    fn power_commands_golden() {
        let bus = RecordingBus::new();
        let mut d = driver(&bus);
        d.sys_run().unwrap();
        d.standby().unwrap();
        d.sleep().unwrap();
        assert_eq!(
            bus.events(),
            vec![Event::Cmd(1), Event::Cmd(2), Event::Cmd(3)]
        );
        let _transport = d.release();
    }

    #[test]
    fn register_access_golden() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0xABCD]);
        let mut d = driver(&bus);
        d.write_reg(0x1234, 0x5678).unwrap();
        assert_eq!(d.read_reg(0x1234).unwrap(), 0xABCD);
        assert_eq!(
            bus.events(),
            vec![
                Event::Cmd(0x0011),
                Event::Write(vec![0x1234]),
                Event::Write(vec![0x5678]),
                Event::Cmd(0x0010),
                Event::Write(vec![0x1234]),
                Event::Read(vec![0xABCD]),
            ]
        );
    }

    /// A fake RST pin that logs its levels.
    #[derive(Default)]
    struct FakeRst {
        levels: std::vec::Vec<bool>,
        fail: bool,
    }

    impl embedded_hal::digital::ErrorType for FakeRst {
        type Error = MockError;
    }

    impl OutputPin for FakeRst {
        fn set_low(&mut self) -> Result<(), MockError> {
            if self.fail {
                return Err(MockError);
            }
            self.levels.push(false);
            Ok(())
        }

        fn set_high(&mut self) -> Result<(), MockError> {
            self.levels.push(true);
            Ok(())
        }
    }

    #[test]
    fn reset_pulses_rst_and_waits_for_hrdy() {
        let bus = RecordingBus::new();
        bus.script_hrdy(&[false, true]);
        let mut rst = FakeRst::default();
        let mut delay = bus.delay();
        driver(&bus).reset(&mut rst, &mut delay).unwrap();
        assert_eq!(rst.levels, vec![false, true]);
        assert_eq!(bus.delayed_ns(), 10_000_000 + 1_500_000_000 + 1_000_000);
        assert_eq!(bus.events(), vec![Event::BusyWait]);
    }

    #[test]
    fn reset_reports_faults_and_timeout() {
        let bus = RecordingBus::new();
        let mut rst = FakeRst {
            fail: true,
            ..FakeRst::default()
        };
        let mut delay = bus.delay();
        let err = driver(&bus).reset(&mut rst, &mut delay).unwrap_err();
        assert_eq!(err, Error::Transport(transport::Error::Pin(MockError)));
        bus.set_hrdy_default(false);
        let mut rst = FakeRst::default();
        let err = driver(&bus).reset(&mut rst, &mut delay).unwrap_err();
        assert_eq!(
            err,
            Error::Transport(transport::Error::BusyTimeout {
                stage: transport::Stage::Explicit
            })
        );
    }

    #[test]
    fn errors_have_text() {
        let bad: TestError = Error::BadDevInfo {
            width: 0,
            height: 0,
        };
        let wrapped: TestError = Error::Transport(transport::Error::Spi(MockError));
        assert_eq!(bad.to_string(), "device info has a bad panel size");
        assert_eq!(wrapped.to_string(), "SPI bus error");
        let area: TestError = crate::AreaError::Empty.into();
        assert_eq!(area.to_string(), "area is empty");
        assert_eq!(
            TestError::BadSource.to_string(),
            "source buffer is too short"
        );
        assert_eq!(TestError::BadChunk.to_string(), "chunk size is not valid");
        assert_eq!(TestError::LutBusy.to_string(), "LUT engine stays busy");
        let mismatch = TestError::VcomMismatch { wrote: 1, read: 2 };
        assert_eq!(mismatch.to_string(), "VCOM read back 2 mV, wrote 1 mV");
    }
}
