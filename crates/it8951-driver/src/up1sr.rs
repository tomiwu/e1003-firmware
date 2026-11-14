//! The stored value of `UP1SR+2` (issue 268).
//!
//! A one-word register read can return the reply word of the read before it. The old load
//! path read `UP1SR+2`, cleared bit 2 and wrote the result back. One stale read (the `LISAR` low
//! word `0xBE78`) put `0x0E78` into the register, and every later refresh had a weak drive.
//!
//! Now the driver reads `UP1SR+2` only once, at the cold start, and keeps the value with bit 2
//! clear. Each 4bpp load writes the kept value and reads nothing. After each refresh,
//! [`It8951::up1sr_guard`] reads the register and writes the kept value again when it differs.
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiBus;

use crate::driver::{DriverResult, It8951};
use crate::image::{REG_UP1SR_HIGH, UP1SR_1BPP_BIT};

/// The value of `UP1SR+2` with the 1bpp bit clear.
///
/// Source: our own cold-start read on the reTerminal E1003 and the device logs of issue 268.
/// Every diag line of the good runs (block 1, 12 taps; block 3, taps 1 to 3) read `0x0020`.
/// The `ESPHome` driver does a read-modify-write and has no constant.
pub const UP1SR_HIGH_VALUE: u16 = 0x0020;

/// The result of the cold-start read of `UP1SR+2`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Up1srStart {
    /// The first read.
    pub first: u16,
    /// The second read, right after the first.
    pub second: u16,
    /// The value that the driver keeps and writes before each load.
    pub value: u16,
}

impl Up1srStart {
    /// Makes the result of two reads. See [`up1sr_value`].
    #[must_use]
    pub fn from_reads(first: u16, second: u16) -> Self {
        Self {
            first,
            second,
            value: up1sr_value(first, second),
        }
    }

    /// True when the reads did not give a usable value and the driver keeps
    /// [`UP1SR_HIGH_VALUE`]. The caller logs a warning.
    #[must_use]
    pub fn fallback(&self) -> bool {
        !(self.first == self.second && clear_1bpp(self.first) == UP1SR_HIGH_VALUE)
    }
}

/// The value to keep from two reads of `UP1SR+2`: the read with bit 2 clear when both reads
/// agree and the result is [`UP1SR_HIGH_VALUE`]. Otherwise [`UP1SR_HIGH_VALUE`].
#[must_use]
pub fn up1sr_value(first: u16, second: u16) -> u16 {
    if first == second && clear_1bpp(first) == UP1SR_HIGH_VALUE {
        clear_1bpp(first)
    } else {
        UP1SR_HIGH_VALUE
    }
}

const fn clear_1bpp(value: u16) -> u16 {
    value & !UP1SR_1BPP_BIT
}

impl<SPI, CS, HRDY, D> It8951<SPI, CS, HRDY, D>
where
    SPI: SpiBus,
    CS: OutputPin,
    HRDY: InputPin<Error = CS::Error>,
    D: DelayNs,
{
    /// Reads `UP1SR+2` two times and keeps the value of [`up1sr_value`]. Call it once at the
    /// cold start, at the slow init clock.
    ///
    /// # Errors
    /// [`crate::driver::Error::Transport`] on a transport fault.
    pub fn up1sr_cold_read(&mut self) -> DriverResult<Up1srStart, SPI, CS> {
        let first = self.read_reg(REG_UP1SR_HIGH)?;
        let second = self.read_reg(REG_UP1SR_HIGH)?;
        let start = Up1srStart::from_reads(first, second);
        self.up1sr_high = start.value;
        Ok(start)
    }

    /// The value of `UP1SR+2` that the driver writes before each load.
    #[must_use]
    pub fn up1sr_high(&self) -> u16 {
        self.up1sr_high
    }

    /// Keeps `value` with bit 2 clear (for a wake start with the value of the cold start).
    pub fn set_up1sr_high(&mut self, value: u16) {
        self.up1sr_high = clear_1bpp(value);
    }

    /// Writes the kept value to `UP1SR+2` with no read (before each 4bpp load).
    pub(crate) fn write_up1sr_high(&mut self) -> DriverResult<(), SPI, CS> {
        self.write_reg(REG_UP1SR_HIGH, self.up1sr_high)
    }

    /// Reads `UP1SR+2`. When it is not the kept value, writes the kept value one time and
    /// returns the read value. The caller logs `up1sr fix`. Call it after each refresh.
    ///
    /// # Errors
    /// [`crate::driver::Error::Transport`] on a transport fault.
    pub fn up1sr_guard(&mut self) -> DriverResult<Option<u16>, SPI, CS> {
        let read = self.read_reg(REG_UP1SR_HIGH)?;
        if read == self.up1sr_high {
            return Ok(None);
        }
        self.write_up1sr_high()?;
        Ok(Some(read))
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::Area;
    use crate::driver::{CMD_REG_RD, CMD_REG_WR};
    use crate::image::{FULL_FRAME_BYTES, REG_LISAR, REG_LUTAFSR};
    use crate::testing::{BusCs, BusDelay, BusHrdy, BusSpi, Event, RecordingBus};
    use crate::transport::Transport;
    use std::vec;
    use std::vec::Vec;

    type Drv<'a> = It8951<BusSpi<'a>, BusCs<'a>, BusHrdy<'a>, BusDelay<'a>>;

    /// The `LISAR` low word of the device; block 3 read it as the stale `UP1SR+2` reply.
    const STALE: u16 = 0xBE78;
    /// The settle time of the reply latch model: longer than nothing, shorter than the new
    /// frame and preamble settle delays together.
    const LATCH_NS: u64 = 15_000;

    fn driver(bus: &RecordingBus) -> Drv<'_> {
        It8951::new(Transport::new(
            bus.spi(),
            bus.cs(),
            bus.hrdy(),
            bus.delay(),
            5,
        ))
    }

    /// The register reads and writes of `events` as `(cmd, addr)`.
    fn reg_ops(events: &[Event]) -> Vec<(u16, u16)> {
        events
            .windows(2)
            .filter_map(|pair| match pair {
                [Event::Cmd(cmd), Event::Write(addr)]
                    if *cmd == CMD_REG_RD || *cmd == CMD_REG_WR =>
                {
                    addr.first().map(|a| (*cmd, *a))
                }
                _ => None,
            })
            .collect()
    }

    fn up1sr_writes(events: &[Event]) -> Vec<u16> {
        events
            .windows(3)
            .filter_map(|w| match w {
                [Event::Cmd(CMD_REG_WR), Event::Write(a), Event::Write(v)]
                    if a == &[REG_UP1SR_HIGH] =>
                {
                    v.first().copied()
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn reply_latch_old_read_reg_is_stale_and_new_read_reg_is_fresh() {
        let old_bus = RecordingBus::new();
        old_bus.reply_latch(LATCH_NS, STALE);
        old_bus.script_reads(&[UP1SR_HIGH_VALUE]);
        let mut old = driver(&old_bus);
        old.set_bus_settle_us(0);
        assert_eq!(old.read_reg(REG_UP1SR_HIGH).unwrap(), STALE);

        let new_bus = RecordingBus::new();
        new_bus.reply_latch(LATCH_NS, STALE);
        new_bus.script_reads(&[UP1SR_HIGH_VALUE]);
        assert_eq!(
            driver(&new_bus).read_reg(REG_UP1SR_HIGH).unwrap(),
            UP1SR_HIGH_VALUE
        );
    }

    #[test]
    fn reply_latch_new_reads_follow_the_script_after_a_lisar_read() {
        let bus = RecordingBus::new();
        bus.reply_latch(LATCH_NS, 0);
        bus.script_reads(&[0x003D, STALE, UP1SR_HIGH_VALUE, UP1SR_HIGH_VALUE]);
        let mut d = driver(&bus);
        assert_eq!(d.read_load_address().unwrap(), 0x003D_BE78);
        let start = d.up1sr_cold_read().unwrap();
        assert_eq!(start.first, UP1SR_HIGH_VALUE);
        assert!(!start.fallback());
    }

    #[test]
    fn stale_up1sr_read_never_reaches_the_register() {
        let bus = RecordingBus::new();
        bus.script_reads(&[STALE, STALE]);
        let mut d = driver(&bus);
        let start = d.up1sr_cold_read().unwrap();
        assert_eq!(start.value, UP1SR_HIGH_VALUE);
        assert!(start.fallback());
        let cold = bus.events().len();
        bus.script_reads(&[0, 0]);
        let src = vec![0x5A_u8; FULL_FRAME_BYTES];
        let area = Area::new(1120, 400, 64, 8).unwrap();
        d.load_area_mirrored_esphome(0x003D_BE78, area, &src)
            .unwrap();
        d.load_area_mirrored(0x003D_BE78, area, &src).unwrap();
        let events = bus.events();
        let load = &events[cold..];
        assert_eq!(up1sr_writes(load), vec![UP1SR_HIGH_VALUE, UP1SR_HIGH_VALUE]);
        assert!(!reg_ops(load).contains(&(CMD_REG_RD, REG_UP1SR_HIGH)));
        let reads: Vec<u16> = reg_ops(load)
            .into_iter()
            .filter_map(|(cmd, addr)| (cmd == CMD_REG_RD).then_some(addr))
            .collect();
        assert_eq!(
            reads,
            vec![REG_LUTAFSR, REG_LUTAFSR],
            "only the LUT waits read"
        );
    }

    #[test]
    fn load_writes_the_kept_value_after_the_load_address() {
        let bus = RecordingBus::new();
        let mut d = driver(&bus);
        d.set_up1sr_high(0x0024);
        assert_eq!(d.up1sr_high(), UP1SR_HIGH_VALUE);
        let src = vec![0_u8; FULL_FRAME_BYTES];
        d.load_white_mirrored_esphome(0, Area::new(0, 0, 8, 1).unwrap())
            .unwrap();
        d.load_area_mirrored_esphome(0, Area::new(0, 0, 8, 1).unwrap(), &src)
            .unwrap();
        let ops = reg_ops(&bus.events());
        let lut = (CMD_REG_RD, REG_LUTAFSR);
        let load = [
            lut,
            (CMD_REG_WR, REG_LISAR + 2),
            (CMD_REG_WR, REG_LISAR),
            (CMD_REG_WR, REG_UP1SR_HIGH),
        ];
        assert_eq!(ops, [load, load].concat());
    }

    #[test]
    fn cold_read_keeps_a_good_value_and_falls_back_otherwise() {
        let cases = [
            ((0x0020, 0x0020), 0x0020, false),
            ((0x0024, 0x0024), 0x0020, false),
            ((0x0020, STALE), 0x0020, true),
            ((0x0E78, 0x0E78), 0x0020, true),
            ((0x0000, 0x0000), 0x0020, true),
        ];
        for ((first, second), value, fallback) in cases {
            let bus = RecordingBus::new();
            bus.script_reads(&[first, second]);
            let mut d = driver(&bus);
            let start = d.up1sr_cold_read().unwrap();
            assert_eq!(start, Up1srStart::from_reads(first, second));
            assert_eq!((start.value, start.fallback()), (value, fallback));
            assert_eq!(d.up1sr_high(), value);
            assert_eq!(
                reg_ops(&bus.events()),
                vec![(CMD_REG_RD, REG_UP1SR_HIGH), (CMD_REG_RD, REG_UP1SR_HIGH)]
            );
        }
    }

    #[test]
    fn guard_writes_the_kept_value_once_when_the_register_differs() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0x0E78, UP1SR_HIGH_VALUE]);
        let mut d = driver(&bus);
        assert_eq!(d.up1sr_guard().unwrap(), Some(0x0E78));
        assert_eq!(up1sr_writes(&bus.events()), vec![UP1SR_HIGH_VALUE]);
        assert_eq!(d.up1sr_guard().unwrap(), None);
        assert_eq!(up1sr_writes(&bus.events()), vec![UP1SR_HIGH_VALUE]);
    }

    #[test]
    fn faults_are_reported() {
        let bus = RecordingBus::new();
        bus.fail_spi(true);
        let mut d = driver(&bus);
        assert!(d.up1sr_cold_read().is_err());
        assert!(d.up1sr_guard().is_err());
    }
}
