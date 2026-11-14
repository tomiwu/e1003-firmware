//! The IT8951 SPI transport: preambles, ready-pin waits and word transfers.
//!
//! Every word goes on the wire big-endian. Each frame sets CS low first, then waits for HRDY
//! high before the preamble and before each data phase (the order of the reference driver).
//!
//! Issue 268: a frame waits [`SETTLE_US`] after CS low before its first HRDY sample, and a read
//! waits [`SETTLE_US`] again after the read preamble. Without these waits, a one-word read
//! sometimes returned the reply word of the read before it.
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiBus;

use crate::{WaitError, wait_ready};

/// Preamble of a command word.
pub const PREAMBLE_CMD: u16 = 0x6000;
/// Preamble of a data write.
pub const PREAMBLE_WRITE: u16 = 0x0000;
/// Preamble of a data read. One dummy word follows it.
pub const PREAMBLE_READ: u16 = 0x1000;

/// Poll period of the ready-pin wait, in microseconds.
const POLL_US: u32 = 1000;
/// Poll period of the short spin before a frame phase, in microseconds (issue 231).
///
/// The firmware delay spins for waits below 1 ms and yields to `FreeRTOS` for longer waits.
/// A yield costs one tick (10 ms), so a 1 ms poll after each chunk made the load slow.
pub const SPIN_POLL_US: u32 = 2;
/// Most spin polls before a frame phase falls back to [`POLL_US`] polls (about 1 ms).
pub const SPIN_POLLS: u32 = 500;
/// Settle delay in microseconds after CS low (before the first HRDY sample of a frame) and
/// after the read preamble (issue 268).
pub const SETTLE_US: u32 = 10;
/// Most words that one SPI write carries (one image chunk of [`crate::image::MAX_CHUNK_BYTES`]).
pub const BULK_WORDS: usize = crate::image::MAX_CHUNK_BYTES / 2;

/// The part of a frame in which an error happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The wait before the preamble.
    Preamble,
    /// The wait before a data phase.
    Data,
    /// A call to [`Transport::wait_ready`].
    Explicit,
}

/// Transport errors. `SE` is the SPI error and `PE` is the pin error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error<SE, PE> {
    /// The SPI bus failed.
    Spi(SE),
    /// A pin call failed.
    Pin(PE),
    /// HRDY stayed low for the whole time-out.
    BusyTimeout {
        /// The part of the frame in which the wait ended.
        stage: Stage,
    },
}

impl<SE, PE> core::fmt::Display for Error<SE, PE> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Spi(_) => f.write_str("SPI bus error"),
            Self::Pin(_) => f.write_str("pin error"),
            Self::BusyTimeout { .. } => f.write_str("ready pin stayed low"),
        }
    }
}

impl<SE: core::fmt::Debug, PE: core::fmt::Debug> core::error::Error for Error<SE, PE> {}

/// Result of a transport call.
pub type TransportResult<T, SPI, CS> = Result<
    T,
    Error<
        <SPI as embedded_hal::spi::ErrorType>::Error,
        <CS as embedded_hal::digital::ErrorType>::Error,
    >,
>;

/// The SPI transport of the IT8951.
#[derive(Debug)]
pub struct Transport<SPI, CS, HRDY, D> {
    spi: SPI,
    cs: CS,
    hrdy: HRDY,
    delay: D,
    timeout_ms: u32,
    settle_us: u32,
    settle_total_us: u64,
}

impl<SPI, CS, HRDY, D> Transport<SPI, CS, HRDY, D>
where
    SPI: SpiBus,
    CS: OutputPin,
    HRDY: InputPin<Error = CS::Error>,
    D: DelayNs,
{
    /// Makes a transport. `timeout_ms` is the longest wait for HRDY high in one phase. The
    /// settle delay is [`SETTLE_US`].
    pub fn new(spi: SPI, cs: CS, hrdy: HRDY, delay: D, timeout_ms: u32) -> Self {
        Self {
            spi,
            cs,
            hrdy,
            delay,
            timeout_ms,
            settle_us: SETTLE_US,
            settle_total_us: 0,
        }
    }

    /// Sets the settle delay in microseconds. 0 gives the old timing without settle delays.
    pub fn set_settle_us(&mut self, us: u32) {
        self.settle_us = us;
    }

    /// Total settle delay since the transport was made, in microseconds (the added bus cost
    /// of issue 268).
    #[must_use]
    pub fn settle_total_us(&self) -> u64 {
        self.settle_total_us
    }

    /// Gives back the bus, the pins and the delay.
    pub fn release(self) -> (SPI, CS, HRDY, D) {
        (self.spi, self.cs, self.hrdy, self.delay)
    }

    /// Waits until HRDY is high.
    ///
    /// # Errors
    /// [`Error::BusyTimeout`] when HRDY stays low for `timeout_ms`, [`Error::Pin`] on a pin fault.
    pub fn wait_ready(&mut self, timeout_ms: u32) -> TransportResult<(), SPI, CS> {
        self.wait(timeout_ms, Stage::Explicit)
    }

    /// Reads HRDY without waiting. `true` means the controller can accept the next transfer.
    ///
    /// # Errors
    /// [`Error::Pin`] on a pin fault.
    pub fn hrdy_is_high(&mut self) -> TransportResult<bool, SPI, CS> {
        self.hrdy.is_high().map_err(Error::Pin)
    }

    /// Waits `ms` milliseconds with the transport delay.
    pub fn delay_ms(&mut self, ms: u32) {
        self.delay.delay_ms(ms);
    }

    /// Writes a command word.
    ///
    /// # Errors
    /// An [`Error`] from the bus, a pin or a ready wait.
    pub fn write_cmd(&mut self, cmd: u16) -> TransportResult<(), SPI, CS> {
        self.write_frame(PREAMBLE_CMD, &[cmd])
    }

    /// Writes one data word.
    ///
    /// # Errors
    /// An [`Error`] from the bus, a pin or a ready wait.
    pub fn write_word(&mut self, word: u16) -> TransportResult<(), SPI, CS> {
        self.write_frame(PREAMBLE_WRITE, &[word])
    }

    /// Writes data words in one frame.
    ///
    /// # Errors
    /// An [`Error`] from the bus, a pin or a ready wait.
    pub fn write_words(&mut self, words: &[u16]) -> TransportResult<(), SPI, CS> {
        self.framed(|t| {
            t.send(PREAMBLE_WRITE)?;
            t.wait(t.timeout_ms, Stage::Data)?;
            words
                .chunks(BULK_WORDS)
                .try_for_each(|part| t.send_bulk(part))
        })
    }

    /// Reads one data word.
    ///
    /// # Errors
    /// An [`Error`] from the bus, a pin or a ready wait.
    pub fn read_word(&mut self) -> TransportResult<u16, SPI, CS> {
        let mut buffer = [0_u16];
        self.read_words(&mut buffer)?;
        let [word] = buffer;
        Ok(word)
    }

    /// Reads data words in one frame. The dummy word is dropped.
    ///
    /// # Errors
    /// An [`Error`] from the bus, a pin or a ready wait.
    pub fn read_words(&mut self, words: &mut [u16]) -> TransportResult<(), SPI, CS> {
        self.framed(|t| {
            t.send(PREAMBLE_READ)?;
            t.settle();
            t.wait(t.timeout_ms, Stage::Data)?;
            t.receive()?;
            t.wait(t.timeout_ms, Stage::Data)?;
            words.iter_mut().try_for_each(|word| {
                *word = t.receive()?;
                Ok(())
            })
        })
    }

    /// Writes data bytes that are already in wire order in one frame with one SPI write.
    ///
    /// # Errors
    /// An [`Error`] from the bus, a pin or a ready wait.
    pub fn write_wire_bytes(&mut self, bytes: &[u8]) -> TransportResult<(), SPI, CS> {
        self.framed(|t| {
            t.send(PREAMBLE_WRITE)?;
            t.wait(t.timeout_ms, Stage::Data)?;
            t.spi.write(bytes).map_err(Error::Spi)
        })
    }

    fn write_frame(&mut self, preamble: u16, words: &[u16]) -> TransportResult<(), SPI, CS> {
        self.framed(|t| {
            t.send(preamble)?;
            t.wait(t.timeout_ms, Stage::Data)?;
            words.iter().try_for_each(|word| t.send(*word))
        })
    }

    /// Sets CS low, waits for HRDY, runs `body`, then sets CS high (also after an error).
    fn framed<T>(
        &mut self,
        body: impl FnOnce(&mut Self) -> TransportResult<T, SPI, CS>,
    ) -> TransportResult<T, SPI, CS> {
        self.cs.set_low().map_err(Error::Pin)?;
        self.settle();
        let result = self
            .wait(self.timeout_ms, Stage::Preamble)
            .and_then(|()| body(self))
            .and_then(|value| self.spi.flush().map(|()| value).map_err(Error::Spi));
        let released = self.cs.set_high().map_err(Error::Pin);
        let value = result?;
        released.map(|()| value)
    }

    /// Waits the settle delay and adds it to the total.
    fn settle(&mut self) {
        if self.settle_us > 0 {
            self.delay.delay_us(self.settle_us);
            self.settle_total_us = self
                .settle_total_us
                .saturating_add(u64::from(self.settle_us));
        }
    }

    fn send(&mut self, word: u16) -> TransportResult<(), SPI, CS> {
        self.spi.write(&word.to_be_bytes()).map_err(Error::Spi)
    }

    /// Sends up to [`BULK_WORDS`] words with one SPI write.
    fn send_bulk(&mut self, words: &[u16]) -> TransportResult<(), SPI, CS> {
        let mut bytes = [0_u8; BULK_WORDS * 2];
        for (pair, word) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(words) {
            *pair = word.to_be_bytes();
        }
        let used = bytes.get(..words.len() * 2).unwrap_or_default();
        self.spi.write(used).map_err(Error::Spi)
    }

    fn receive(&mut self) -> TransportResult<u16, SPI, CS> {
        let mut bytes = [0_u8; 2];
        self.spi.read(&mut bytes).map_err(Error::Spi)?;
        Ok(u16::from_be_bytes(bytes))
    }

    /// Waits for HRDY. A frame phase spins for [`SPIN_POLLS`] short polls first.
    fn wait(&mut self, timeout_ms: u32, stage: Stage) -> TransportResult<(), SPI, CS> {
        let spun = match stage {
            Stage::Explicit => Err(WaitError::Timeout),
            Stage::Preamble | Stage::Data => {
                wait_ready(&mut self.hrdy, &mut self.delay, SPIN_POLL_US, SPIN_POLLS)
            }
        };
        spun.or_else(|e| match e {
            WaitError::Timeout => wait_ready(&mut self.hrdy, &mut self.delay, POLL_US, timeout_ms),
            WaitError::Pin(_) => Err(e),
        })
        .map_err(|e| match e {
            WaitError::Pin(pe) => Error::Pin(pe),
            WaitError::Timeout => Error::BusyTimeout { stage },
        })
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::testing::{Event, MockError, RecordingBus};
    use proptest::prelude::*;
    use std::string::ToString;
    use std::vec;

    type Bus<'a> = Transport<
        crate::testing::BusSpi<'a>,
        crate::testing::BusCs<'a>,
        crate::testing::BusHrdy<'a>,
        crate::testing::BusDelay<'a>,
    >;

    fn transport(bus: &RecordingBus) -> Bus<'_> {
        Transport::new(bus.spi(), bus.cs(), bus.hrdy(), bus.delay(), 5)
    }

    #[test]
    fn write_cmd_golden() {
        let bus = RecordingBus::new();
        transport(&bus).write_cmd(0x0011).unwrap();
        assert_eq!(bus.events(), vec![Event::Cmd(0x0011)]);
        assert!(!bus.cs_selected());
    }

    #[test]
    fn write_word_golden() {
        let bus = RecordingBus::new();
        transport(&bus).write_word(0xBEEF).unwrap();
        assert_eq!(bus.events(), vec![Event::Write(vec![0xBEEF])]);
    }

    #[test]
    fn write_words_golden() {
        let bus = RecordingBus::new();
        transport(&bus).write_words(&[1, 2, 0xFFFF]).unwrap();
        assert_eq!(bus.events(), vec![Event::Write(vec![1, 2, 0xFFFF])]);
    }

    #[test]
    fn write_words_uses_one_spi_write_per_bulk() {
        let bus = RecordingBus::new();
        let words: std::vec::Vec<u16> = (0..u16::try_from(BULK_WORDS).unwrap()).collect();
        transport(&bus).write_words(&words).unwrap();
        assert_eq!(bus.spi_writes(), 2);
        assert_eq!(bus.events(), vec![Event::Write(words.clone())]);
        let more: std::vec::Vec<u16> = (0..u16::try_from(BULK_WORDS + 3).unwrap()).collect();
        let before = bus.spi_writes();
        transport(&bus).write_words(&more).unwrap();
        assert_eq!(bus.spi_writes() - before, 3);
    }

    #[test]
    fn read_word_golden() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0x1234]);
        assert_eq!(transport(&bus).read_word().unwrap(), 0x1234);
        assert_eq!(bus.events(), vec![Event::Read(vec![0x1234])]);
    }

    #[test]
    fn read_words_golden() {
        let bus = RecordingBus::new();
        bus.script_reads(&[7, 8, 9]);
        let mut out = [0_u16; 3];
        transport(&bus).read_words(&mut out).unwrap();
        assert_eq!(out, [7, 8, 9]);
        assert_eq!(bus.events(), vec![Event::Read(vec![7, 8, 9])]);
    }

    #[test]
    fn busy_polls_are_logged_before_the_frame() {
        let bus = RecordingBus::new();
        bus.script_hrdy(&[false, false, true]);
        transport(&bus).write_cmd(0x0001).unwrap();
        assert_eq!(
            bus.events(),
            vec![Event::BusyWait, Event::BusyWait, Event::Cmd(0x0001)]
        );
    }

    #[test]
    fn busy_before_data_phase_is_waited() {
        let bus = RecordingBus::new();
        bus.script_hrdy(&[true, false, true]);
        transport(&bus).write_word(3).unwrap();
        assert_eq!(bus.events(), vec![Event::BusyWait, Event::Write(vec![3])]);
    }

    #[test]
    fn stuck_low_before_preamble_times_out() {
        let bus = RecordingBus::new();
        bus.set_hrdy_default(false);
        let err = transport(&bus).write_cmd(1).unwrap_err();
        assert_eq!(
            err,
            Error::BusyTimeout {
                stage: Stage::Preamble
            }
        );
        assert_eq!(bus.events().len(), 5 + SPIN_POLLS as usize);
        assert_eq!(
            bus.delayed_ns(),
            u64::from(SETTLE_US + SPIN_POLLS * SPIN_POLL_US) * 1000 + 5_000_000
        );
    }

    #[test]
    fn short_busy_before_a_frame_spins_and_does_not_yield() {
        let bus = RecordingBus::new();
        bus.script_hrdy(&[false, false, false, true]);
        transport(&bus).write_word(7).unwrap();
        assert_eq!(
            bus.delayed_ns(),
            u64::from(SETTLE_US + 3 * SPIN_POLL_US) * 1000
        );
    }

    #[test]
    fn each_frame_settles_before_its_first_hrdy_sample() {
        let bus = RecordingBus::new();
        let mut t = transport(&bus);
        t.write_cmd(1).unwrap();
        t.write_words(&[1, 2]).unwrap();
        t.write_wire_bytes(&[1, 2]).unwrap();
        assert_eq!(bus.delayed_ns(), 3 * u64::from(SETTLE_US) * 1000);
        assert_eq!(t.settle_total_us(), 3 * u64::from(SETTLE_US));
    }

    #[test]
    fn a_read_settles_again_after_the_read_preamble() {
        let bus = RecordingBus::new();
        bus.script_reads(&[5]);
        let mut t = transport(&bus);
        assert_eq!(t.read_word().unwrap(), 5);
        assert_eq!(t.settle_total_us(), 2 * u64::from(SETTLE_US));
        assert_eq!(bus.delayed_ns(), 2 * u64::from(SETTLE_US) * 1000);
    }

    #[test]
    fn settle_zero_gives_the_old_timing() {
        let bus = RecordingBus::new();
        bus.script_reads(&[5]);
        let mut t = transport(&bus);
        t.set_settle_us(0);
        t.write_cmd(1).unwrap();
        assert_eq!(t.read_word().unwrap(), 5);
        assert_eq!((bus.delayed_ns(), t.settle_total_us()), (0, 0));
    }

    #[test]
    fn explicit_wait_does_not_spin() {
        let bus = RecordingBus::new();
        bus.script_hrdy(&[false, true]);
        transport(&bus).wait_ready(5).unwrap();
        assert_eq!(bus.delayed_ns(), 1_000_000);
    }

    #[test]
    fn wire_bytes_go_out_in_one_frame_and_one_spi_write() {
        let bus = RecordingBus::new();
        transport(&bus)
            .write_wire_bytes(&[0x12, 0x34, 0xAB, 0xCD])
            .unwrap();
        assert_eq!(bus.events(), vec![Event::Write(vec![0x1234, 0xABCD])]);
        assert_eq!(bus.spi_writes(), 2);
        assert!(!bus.cs_selected());
    }

    #[test]
    fn stuck_low_before_data_times_out_and_releases_cs() {
        let bus = RecordingBus::new();
        bus.script_hrdy(&[true]);
        bus.set_hrdy_default(false);
        let err = transport(&bus).read_word().unwrap_err();
        assert_eq!(err, Error::BusyTimeout { stage: Stage::Data });
        assert!(!bus.cs_selected());
    }

    #[test]
    fn explicit_wait_reports_its_stage() {
        let bus = RecordingBus::new();
        bus.set_hrdy_default(false);
        let err = transport(&bus).wait_ready(2).unwrap_err();
        assert_eq!(
            err,
            Error::BusyTimeout {
                stage: Stage::Explicit
            }
        );
        assert_eq!(transport(&RecordingBus::new()).wait_ready(2), Ok(()));
    }

    #[test]
    fn spi_fault_is_reported_and_cs_released() {
        let bus = RecordingBus::new();
        bus.fail_spi(true);
        assert_eq!(transport(&bus).write_word(1), Err(Error::Spi(MockError)));
        assert!(!bus.cs_selected());
        assert_eq!(transport(&bus).read_word(), Err(Error::Spi(MockError)));
    }

    #[test]
    fn pin_fault_is_reported() {
        let bus = RecordingBus::new();
        bus.fail_pin(true);
        assert_eq!(transport(&bus).write_cmd(1), Err(Error::Pin(MockError)));
    }

    #[test]
    fn cs_fault_after_wait_is_reported() {
        let bus = RecordingBus::new();
        let mut t = Transport::new(bus.spi(), FailingCs, bus.hrdy(), bus.delay(), 1);
        assert_eq!(t.write_cmd(1), Err(Error::Pin(MockError)));
        let (_spi, _cs, _hrdy, _delay) = t.release();
    }

    #[test]
    fn errors_have_text() {
        let spi: Error<MockError, MockError> = Error::Spi(MockError);
        let pin: Error<MockError, MockError> = Error::Pin(MockError);
        let busy: Error<MockError, MockError> = Error::BusyTimeout { stage: Stage::Data };
        assert_eq!(spi.to_string(), "SPI bus error");
        assert_eq!(pin.to_string(), "pin error");
        assert_eq!(busy.to_string(), "ready pin stayed low");
    }

    #[test]
    fn mock_support_paths() {
        use embedded_hal::digital::{InputPin, OutputPin};
        use embedded_hal::spi::SpiBus;
        let bus = RecordingBus::default();
        assert_eq!(bus.hrdy().is_low(), Ok(false));
        let mut spi = bus.spi();
        assert_eq!(spi.transfer(&mut [0], &[0]), Err(MockError));
        assert_eq!(spi.transfer_in_place(&mut [0]), Err(MockError));
        let mut cs = bus.cs();
        cs.set_low().unwrap();
        assert!(bus.cs_selected());
        let mut buf = [9_u8; 2];
        spi.read(&mut buf).unwrap();
        assert_eq!(buf, [0, 0]);
        spi.write(&[0x12, 0x34]).unwrap();
        assert_eq!(bus.events(), vec![]);
        assert_eq!(
            embedded_hal::spi::Error::kind(&MockError),
            embedded_hal::spi::ErrorKind::Other
        );
        assert_eq!(
            embedded_hal::digital::Error::kind(&MockError),
            embedded_hal::digital::ErrorKind::Other
        );
    }

    struct FailingCs;

    impl embedded_hal::digital::ErrorType for FailingCs {
        type Error = MockError;
    }

    impl OutputPin for FailingCs {
        fn set_low(&mut self) -> Result<(), MockError> {
            Err(MockError)
        }

        fn set_high(&mut self) -> Result<(), MockError> {
            Err(MockError)
        }
    }

    proptest! {
        #[test]
        fn words_written_equal_words_logged(words in proptest::collection::vec(any::<u16>(), 1..200)) {
            let bus = RecordingBus::new();
            transport(&bus).write_words(&words).unwrap();
            prop_assert_eq!(bus.events(), vec![Event::Write(words)]);
        }

        #[test]
        fn words_read_equal_words_scripted(words in proptest::collection::vec(any::<u16>(), 1..200)) {
            let bus = RecordingBus::new();
            bus.script_reads(&words);
            let mut out = vec![0_u16; words.len()];
            transport(&bus).read_words(&mut out).unwrap();
            prop_assert_eq!(out, words);
        }
    }
}
