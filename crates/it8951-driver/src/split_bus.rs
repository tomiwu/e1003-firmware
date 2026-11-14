//! An SPI bus with two clocks (issue 268).
//!
//! Register and memory reads at 20 MHz sometimes returned the reply word of the read before.
//! [`SplitBus`] sends every read and every one-word write (preambles, commands, register
//! addresses and values) on the slow device. Only longer writes (the pixel chunks) go on the
//! fast device. The caller drives CS by hand, so the two devices have no CS pin.
use embedded_hal::spi::{ErrorType, SpiBus, SpiDevice};

/// Longest write in bytes that goes on the slow device: one 16-bit word.
pub const SLOW_WRITE_MAX_BYTES: usize = 2;

/// Which device a transfer uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// The slow device (reads and one-word writes).
    Slow,
    /// The fast device (pixel chunks).
    Fast,
}

/// The device of a write of `len` bytes.
#[must_use]
pub const fn write_clock(len: usize) -> Clock {
    if len <= SLOW_WRITE_MAX_BYTES {
        Clock::Slow
    } else {
        Clock::Fast
    }
}

/// An [`SpiBus`] made of two [`SpiDevice`] values on the same lines with different clocks.
#[derive(Debug)]
pub struct SplitBus<S, F> {
    slow: S,
    fast: F,
}

impl<S, F> SplitBus<S, F> {
    /// Makes a bus from the slow and the fast device.
    pub fn new(slow: S, fast: F) -> Self {
        Self { slow, fast }
    }

    /// Gives back the two devices.
    pub fn release(self) -> (S, F) {
        (self.slow, self.fast)
    }
}

impl<S: SpiDevice, F: SpiDevice<Error = S::Error>> ErrorType for SplitBus<S, F> {
    type Error = S::Error;
}

impl<S: SpiDevice, F: SpiDevice<Error = S::Error>> SpiBus for SplitBus<S, F> {
    fn read(&mut self, words: &mut [u8]) -> Result<(), Self::Error> {
        self.slow.read(words)
    }

    fn write(&mut self, words: &[u8]) -> Result<(), Self::Error> {
        match write_clock(words.len()) {
            Clock::Slow => self.slow.write(words),
            Clock::Fast => self.fast.write(words),
        }
    }

    fn transfer(&mut self, read: &mut [u8], write: &[u8]) -> Result<(), Self::Error> {
        self.slow.transfer(read, write)
    }

    fn transfer_in_place(&mut self, words: &mut [u8]) -> Result<(), Self::Error> {
        self.slow.transfer_in_place(words)
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::driver::It8951;
    use crate::image::FULL_FRAME_BYTES;
    use crate::testing::{MockError, RecordingBus};
    use crate::transport::Transport;
    use crate::{Area, PANEL_WIDTH};
    use core::cell::RefCell;
    use embedded_hal::spi::Operation;
    use std::vec;
    use std::vec::Vec;

    /// A fake device: it logs the length of each transfer with its clock and reads zeros.
    struct Fake<'a> {
        clock: Clock,
        log: &'a RefCell<Vec<(Clock, usize)>>,
    }

    impl ErrorType for Fake<'_> {
        type Error = MockError;
    }

    impl SpiDevice for Fake<'_> {
        fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), MockError> {
            for op in operations {
                let len = match op {
                    Operation::Read(buf) => {
                        buf.fill(0);
                        buf.len()
                    }
                    Operation::Write(buf) => buf.len(),
                    Operation::Transfer(read, _) => read.len(),
                    Operation::TransferInPlace(buf) => buf.len(),
                    Operation::DelayNs(_) => 0,
                };
                self.log.borrow_mut().push((self.clock, len));
            }
            Ok(())
        }
    }

    fn split(log: &RefCell<Vec<(Clock, usize)>>) -> SplitBus<Fake<'_>, Fake<'_>> {
        SplitBus::new(
            Fake {
                clock: Clock::Slow,
                log,
            },
            Fake {
                clock: Clock::Fast,
                log,
            },
        )
    }

    #[test]
    fn reads_and_one_word_writes_use_the_slow_clock() {
        let log = RefCell::new(Vec::new());
        let mut bus = split(&log);
        let mut buf = [0_u8; 2];
        bus.write(&[0x10, 0x00]).unwrap();
        bus.read(&mut buf).unwrap();
        bus.transfer(&mut buf, &[1, 2]).unwrap();
        bus.transfer_in_place(&mut buf).unwrap();
        bus.write(&[1, 2, 3, 4]).unwrap();
        bus.flush().unwrap();
        let (_slow, _fast) = bus.release();
        assert_eq!(buf, [0, 0]);
        assert_eq!(
            log.into_inner(),
            vec![
                (Clock::Slow, 2),
                (Clock::Slow, 2),
                (Clock::Slow, 2),
                (Clock::Slow, 2),
                (Clock::Fast, 4)
            ]
        );
    }

    #[test]
    fn write_clock_splits_after_one_word() {
        assert_eq!(write_clock(0), Clock::Slow);
        assert_eq!(write_clock(2), Clock::Slow);
        assert_eq!(write_clock(4), Clock::Fast);
        assert_eq!(write_clock(8192), Clock::Fast);
    }

    #[test]
    fn a_tap_load_sends_only_pixel_chunks_on_the_fast_clock() {
        let log = RefCell::new(Vec::new());
        let rec = RecordingBus::new();
        let mut d = It8951::new(Transport::new(
            split(&log),
            rec.cs(),
            rec.hrdy(),
            rec.delay(),
            5,
        ));
        let src = vec![0_u8; FULL_FRAME_BYTES];
        let area = Area::new(0, 0, PANEL_WIDTH, 16).unwrap();
        d.load_area_mirrored_esphome(0, area, &src).unwrap();
        let (bus, _cs, _hrdy, _delay) = d.release().release();
        let (_slow, _fast) = bus.release();
        let log = log.into_inner();
        let fast: usize = log
            .iter()
            .filter(|(c, _)| *c == Clock::Fast)
            .map(|(_, n)| n)
            .sum();
        assert_eq!(fast, usize::from(PANEL_WIDTH) / 2 * 16);
        assert!(
            log.iter()
                .filter(|(c, _)| *c == Clock::Slow)
                .all(|(_, n)| *n == 2)
        );
    }
}
