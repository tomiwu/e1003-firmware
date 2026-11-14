//! Test support: a recording fake for the SPI bus, the pins and the delay.
//!
//! [`RecordingBus`] holds one shared log. Its handles ([`RecordingBus::spi`],
//! [`RecordingBus::cs`], [`RecordingBus::hrdy`], [`RecordingBus::delay`]) plug into
//! [`crate::transport::Transport`]. The bus decodes the preambles and logs [`Event`] values.
//! It also logs the raw line activity as [`Wire`] values: CS edges, words and HRDY polls.
//! [`RecordingBus::reply_latch`] adds the timing model of a stale reply word (issue 268).
extern crate std;

use core::cell::RefCell;
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{self, InputPin, OutputPin};
use embedded_hal::spi::{self, SpiBus};
use std::collections::VecDeque;
use std::vec::Vec;

use crate::transport::{PREAMBLE_CMD, PREAMBLE_READ, PREAMBLE_WRITE};

/// One logged bus event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A command word.
    Cmd(u16),
    /// Data words that the host wrote in one frame.
    Write(Vec<u16>),
    /// Data words that the host read in one frame (the dummy word is not logged).
    Read(Vec<u16>),
    /// HRDY was low at one poll.
    BusyWait,
}

/// One raw item on the lines of the bus, in time order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    /// CS went low (frame start).
    CsLow,
    /// CS went high (frame end).
    CsHigh,
    /// A word that the host sent on MOSI.
    Out(u16),
    /// A word that the host read on MISO (also the dummy word of a read).
    In(u16),
    /// One poll of HRDY.
    Hrdy,
}

/// The error of the fake bus and pins. The test sets it with the `fail_*` methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MockError;

impl spi::Error for MockError {
    fn kind(&self) -> spi::ErrorKind {
        spi::ErrorKind::Other
    }
}

impl digital::Error for MockError {
    fn kind(&self) -> digital::ErrorKind {
        digital::ErrorKind::Other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Cmd,
    Write,
    ReadDummy,
    Read,
}

/// The reply latch model of the controller (issue 268).
///
/// The controller fetches a reply after the frame that asks for it. A read frame whose first
/// data word comes less than `settle_ns` after the end of the frame before it gets the old
/// word of the latch. The scripted word stays queued for the next read frame.
#[derive(Debug, Clone, Copy)]
struct Latch {
    settle_ns: u64,
    word: u16,
    frame_end_ns: u64,
    stale: Option<bool>,
}

#[derive(Debug, Default)]
struct Faults {
    spi: bool,
    pin: bool,
}

#[derive(Debug)]
struct State {
    events: Vec<Event>,
    wire: Vec<Wire>,
    hrdy_script: VecDeque<bool>,
    hrdy_default: bool,
    read_values: VecDeque<u16>,
    phase: Phase,
    extend: bool,
    fail: Faults,
    cs_low: bool,
    delayed_ns: u64,
    spi_writes: usize,
    latch: Option<Latch>,
}

/// A recording fake. The test scripts the HRDY levels and the read values.
#[derive(Debug)]
pub struct RecordingBus {
    state: RefCell<State>,
}

impl Default for RecordingBus {
    fn default() -> Self {
        Self::new()
    }
}

impl RecordingBus {
    /// Makes a bus with HRDY always high and no read values.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: RefCell::new(State {
                events: Vec::new(),
                wire: Vec::new(),
                hrdy_script: VecDeque::new(),
                hrdy_default: true,
                read_values: VecDeque::new(),
                phase: Phase::Idle,
                extend: false,
                fail: Faults::default(),
                cs_low: false,
                delayed_ns: 0,
                spi_writes: 0,
                latch: None,
            }),
        }
    }

    /// Queues HRDY levels. Each pin read takes one level.
    pub fn script_hrdy(&self, levels: &[bool]) {
        self.state
            .borrow_mut()
            .hrdy_script
            .extend(levels.iter().copied());
    }

    /// Sets the HRDY level after the script is empty.
    pub fn set_hrdy_default(&self, high: bool) {
        self.state.borrow_mut().hrdy_default = high;
    }

    /// Queues the words that the next reads return.
    pub fn script_reads(&self, words: &[u16]) {
        self.state
            .borrow_mut()
            .read_values
            .extend(words.iter().copied());
    }

    /// Turns on the reply latch model. The latch holds `word` first.
    ///
    /// A read frame whose first data word comes less than `settle_ns` of delay time after the
    /// end of the frame before it reads the word in the latch (a stale reply) and does not take
    /// a scripted word. A later read frame gets a fresh word from the script, and the latch
    /// then holds the last word of that frame.
    pub fn reply_latch(&self, settle_ns: u64, word: u16) {
        self.state.borrow_mut().latch = Some(Latch {
            settle_ns,
            word,
            frame_end_ns: 0,
            stale: None,
        });
    }

    /// Makes every SPI call fail (or not).
    pub fn fail_spi(&self, fail: bool) {
        self.state.borrow_mut().fail.spi = fail;
    }

    /// Makes every pin call fail (or not).
    pub fn fail_pin(&self, fail: bool) {
        self.state.borrow_mut().fail.pin = fail;
    }

    /// The logged events.
    #[must_use]
    pub fn events(&self) -> Vec<Event> {
        self.state.borrow().events.clone()
    }

    /// The raw line log.
    #[must_use]
    pub fn wire(&self) -> Vec<Wire> {
        self.state.borrow().wire.clone()
    }

    /// The level of the chip select line: `true` means selected (low).
    #[must_use]
    pub fn cs_selected(&self) -> bool {
        self.state.borrow().cs_low
    }

    /// Total delay time in nanoseconds.
    #[must_use]
    pub fn delayed_ns(&self) -> u64 {
        self.state.borrow().delayed_ns
    }

    /// Number of `write` calls on the SPI handle.
    #[must_use]
    pub fn spi_writes(&self) -> usize {
        self.state.borrow().spi_writes
    }

    /// The SPI handle.
    #[must_use]
    pub fn spi(&self) -> BusSpi<'_> {
        BusSpi(self)
    }

    /// The chip select handle.
    #[must_use]
    pub fn cs(&self) -> BusCs<'_> {
        BusCs(self)
    }

    /// The HRDY handle.
    #[must_use]
    pub fn hrdy(&self) -> BusHrdy<'_> {
        BusHrdy(self)
    }

    /// The delay handle.
    #[must_use]
    pub fn delay(&self) -> BusDelay<'_> {
        BusDelay(self)
    }
}

impl State {
    fn write_word(&mut self, word: u16) {
        self.wire.push(Wire::Out(word));
        match self.phase {
            Phase::Idle => self.phase = preamble_phase(word),
            Phase::Cmd => {
                self.events.push(Event::Cmd(word));
                self.phase = Phase::Idle;
            }
            Phase::Write => self.append(word, false),
            Phase::ReadDummy | Phase::Read => {}
        }
    }

    fn read_word(&mut self) -> u16 {
        let word = self.read_data();
        self.wire.push(Wire::In(word));
        word
    }

    fn read_data(&mut self) -> u16 {
        match self.phase {
            Phase::Read => {}
            Phase::ReadDummy => {
                self.phase = Phase::Read;
                return 0;
            }
            _ => return 0,
        }
        let word = match self.stale_reply() {
            Some(old) => old,
            None => self.fresh_reply(),
        };
        self.append(word, true);
        word
    }

    /// The latch word when the latch model is on and this read frame came too early.
    fn stale_reply(&mut self) -> Option<u16> {
        let now = self.delayed_ns;
        let latch = self.latch.as_mut()?;
        let stale = *latch
            .stale
            .get_or_insert(now.saturating_sub(latch.frame_end_ns) < latch.settle_ns);
        stale.then_some(latch.word)
    }

    fn fresh_reply(&mut self) -> u16 {
        let word = self.read_values.pop_front().unwrap_or(0);
        if let Some(latch) = self.latch.as_mut() {
            latch.word = word;
        }
        word
    }

    fn append(&mut self, word: u16, read: bool) {
        if self.extend
            && let Some(Event::Write(words) | Event::Read(words)) = self.events.last_mut()
        {
            words.push(word);
            return;
        }
        let words = std::vec![word];
        self.events.push(if read {
            Event::Read(words)
        } else {
            Event::Write(words)
        });
        self.extend = true;
    }

    fn deselect(&mut self) {
        if let Some(latch) = self.latch.as_mut() {
            latch.frame_end_ns = self.delayed_ns;
            latch.stale = None;
        }
        self.wire.push(Wire::CsHigh);
        self.cs_low = false;
        self.phase = Phase::Idle;
        self.extend = false;
    }
}

fn preamble_phase(word: u16) -> Phase {
    match word {
        PREAMBLE_CMD => Phase::Cmd,
        PREAMBLE_WRITE => Phase::Write,
        PREAMBLE_READ => Phase::ReadDummy,
        _ => Phase::Idle,
    }
}

/// SPI handle of a [`RecordingBus`].
#[derive(Debug)]
pub struct BusSpi<'a>(&'a RecordingBus);

/// Chip select handle of a [`RecordingBus`].
#[derive(Debug)]
pub struct BusCs<'a>(&'a RecordingBus);

/// HRDY handle of a [`RecordingBus`].
#[derive(Debug)]
pub struct BusHrdy<'a>(&'a RecordingBus);

/// Delay handle of a [`RecordingBus`].
#[derive(Debug)]
pub struct BusDelay<'a>(&'a RecordingBus);

impl spi::ErrorType for BusSpi<'_> {
    type Error = MockError;
}

impl SpiBus for BusSpi<'_> {
    fn read(&mut self, words: &mut [u8]) -> Result<(), MockError> {
        let mut state = self.0.state.borrow_mut();
        if state.fail.spi {
            return Err(MockError);
        }
        for pair in words.chunks_mut(2) {
            let bytes = state.read_word().to_be_bytes();
            for (dst, src) in pair.iter_mut().zip(bytes) {
                *dst = src;
            }
        }
        Ok(())
    }

    fn write(&mut self, words: &[u8]) -> Result<(), MockError> {
        let mut state = self.0.state.borrow_mut();
        if state.fail.spi {
            return Err(MockError);
        }
        state.spi_writes += 1;
        for pair in words.as_chunks::<2>().0 {
            state.write_word(u16::from_be_bytes(*pair));
        }
        Ok(())
    }

    fn transfer(&mut self, _read: &mut [u8], _write: &[u8]) -> Result<(), MockError> {
        Err(MockError)
    }

    fn transfer_in_place(&mut self, _words: &mut [u8]) -> Result<(), MockError> {
        Err(MockError)
    }

    fn flush(&mut self) -> Result<(), MockError> {
        Ok(())
    }
}

impl digital::ErrorType for BusCs<'_> {
    type Error = MockError;
}

impl OutputPin for BusCs<'_> {
    fn set_low(&mut self) -> Result<(), MockError> {
        let mut state = self.0.state.borrow_mut();
        if state.fail.pin {
            return Err(MockError);
        }
        state.cs_low = true;
        state.wire.push(Wire::CsLow);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), MockError> {
        let mut state = self.0.state.borrow_mut();
        if state.fail.pin {
            return Err(MockError);
        }
        state.deselect();
        Ok(())
    }
}

impl digital::ErrorType for BusHrdy<'_> {
    type Error = MockError;
}

impl InputPin for BusHrdy<'_> {
    fn is_high(&mut self) -> Result<bool, MockError> {
        let mut state = self.0.state.borrow_mut();
        if state.fail.pin {
            return Err(MockError);
        }
        state.wire.push(Wire::Hrdy);
        let default = state.hrdy_default;
        let high = state.hrdy_script.pop_front().unwrap_or(default);
        if !high {
            state.events.push(Event::BusyWait);
        }
        Ok(high)
    }

    fn is_low(&mut self) -> Result<bool, MockError> {
        self.is_high().map(|high| !high)
    }
}

impl DelayNs for BusDelay<'_> {
    fn delay_ns(&mut self, ns: u32) {
        self.0.state.borrow_mut().delayed_ns += u64::from(ns);
    }
}
