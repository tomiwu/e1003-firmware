//! `ESPHome` partial area path and the two-pass white clear (issue 212).
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiBus;

use crate::PANEL_WIDTH;
use crate::display::Mode;
use crate::driver::{DriverResult, It8951};
use crate::image::FULL_FRAME_BYTES;
use crate::window::{WindowRect, align_window, aligned_area};

/// Grey mode index for pass 2 of variant B (`E1003_PARTIAL_GREY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartialGrey {
    /// Waveform index 2 (`GC16`).
    Gc16,
    /// Waveform index 3 (`GL16`).
    Gl16,
}

impl PartialGrey {
    /// The IT8951 mode for this setting.
    #[must_use]
    pub const fn mode(self) -> Mode {
        match self {
            Self::Gc16 => Mode::GC16,
            Self::Gl16 => Mode::GL16,
        }
    }

    /// Parses `2` or `3` from the build env.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        if value.trim() == "3" {
            Self::Gl16
        } else {
            Self::Gc16
        }
    }
}

impl<SPI, CS, HRDY, D> It8951<SPI, CS, HRDY, D>
where
    SPI: SpiBus,
    CS: OutputPin,
    HRDY: InputPin<Error = CS::Error>,
    D: embedded_hal::delay::DelayNs,
{
    /// `ESPHome` `update_window`: wait for idle LUT, load 4 bpp, `DPY_AREA`, return at once.
    ///
    /// # Errors
    /// See [`Self::load_area_mirrored_esphome`] and [`Self::display_area`].
    pub fn update_window_esphome(
        &mut self,
        addr: u32,
        rect: WindowRect,
        src: &[u8],
        mode: Mode,
    ) -> DriverResult<(), SPI, CS> {
        if src.len() < FULL_FRAME_BYTES {
            return Err(crate::driver::Error::BadSource);
        }
        let area = aligned_area(rect.x, rect.y, rect.w, rect.h)?;
        self.load_area_mirrored_esphome(addr, area, src)?;
        self.display_area(area.mirror_x(), mode)
    }

    /// Variant B pass 1: load all-white 4 bpp and show with `DU`.
    ///
    /// # Errors
    /// See [`Self::load_white_mirrored_esphome`] and [`Self::display_area`].
    pub fn clear_window_esphome(
        &mut self,
        addr: u32,
        rect: WindowRect,
    ) -> DriverResult<(), SPI, CS> {
        let area = aligned_area(rect.x, rect.y, rect.w, rect.h)?;
        self.load_white_mirrored_esphome(addr, area)?;
        self.display_area(area.mirror_x(), Mode::DU)
    }

    /// Sends `SLEEP` only after `LUTAFSR` is 0 (issue 205).
    ///
    /// # Errors
    /// [`crate::driver::Error::LutBusyTimeout`] or a transport fault.
    pub fn sleep_for_power_off(&mut self) -> DriverResult<(), SPI, CS> {
        self.wait_lut_clear_for_sleep()?;
        self.sleep()
    }
}

/// Mirrored x of an `ESPHome`-aligned window (for logs).
#[must_use]
pub fn mirrored_x(x: u16, w: u16) -> u16 {
    let (x, _, w, _) = align_window(x, 0, w, 1);
    PANEL_WIDTH.saturating_sub(x.saturating_add(w))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::driver::It8951;
    use crate::image::{
        CMD_LD_IMG_AREA, CMD_LD_IMG_END, FULL_FRAME_BYTES, REG_LISAR, REG_LUTAFSR, REG_UP1SR_HIGH,
    };
    use crate::testing::{BusCs, BusDelay, BusHrdy, BusSpi, Event, RecordingBus};
    use crate::transport::Transport;
    use std::vec;
    use std::vec::Vec;

    type Drv<'a> = It8951<BusSpi<'a>, BusCs<'a>, BusHrdy<'a>, BusDelay<'a>>;

    fn driver(bus: &RecordingBus) -> Drv<'_> {
        It8951::new(Transport::new(
            bus.spi(),
            bus.cs(),
            bus.hrdy(),
            bus.delay(),
            5,
        ))
    }

    fn frame() -> Vec<u8> {
        vec![0xF0_u8; FULL_FRAME_BYTES]
    }

    fn dpy_mode(events: &[Event]) -> Option<u16> {
        let idx = events.iter().position(|e| *e == Event::Cmd(0x0034))?;
        events.get(idx + 5).and_then(|e| match e {
            Event::Write(v) => v.first().copied(),
            _ => None,
        })
    }

    fn last_cmd(events: &[Event]) -> Option<u16> {
        events.iter().rev().find_map(|e| match e {
            Event::Cmd(c) => Some(*c),
            _ => None,
        })
    }

    #[test]
    fn variant_a_command_order_matches_esphome() {
        let bus = RecordingBus::new();
        // LUTAFSR idle, then UP1SR+2 read (bit 2 set so the clear writes).
        bus.script_reads(&[0, 0x0004]);
        driver(&bus)
            .update_window_esphome(
                0x1234_5678,
                WindowRect {
                    x: 0,
                    y: 0,
                    w: 8,
                    h: 2,
                },
                &frame(),
                Mode::GC16,
            )
            .unwrap();
        let events = bus.events();
        let luta = events.windows(3).position(|w| {
            matches!(
                w,
                [Event::Cmd(0x0010), Event::Write(v), Event::Read(_)] if v == &[REG_LUTAFSR]
            )
        });
        let lisar_hi = events.windows(3).position(|w| {
            matches!(
                w,
                [Event::Cmd(0x0011), Event::Write(v), Event::Write(_)] if v == &[REG_LISAR + 2]
            )
        });
        let lisar_lo = events.windows(3).position(|w| {
            matches!(
                w,
                [Event::Cmd(0x0011), Event::Write(v), Event::Write(_)] if v == &[REG_LISAR]
            )
        });
        let up1 = events.windows(3).position(|w| {
            matches!(
                w,
                [Event::Cmd(0x0010), Event::Write(v), Event::Read(_)] if v == &[REG_UP1SR_HIGH]
            )
        });
        let ld = events
            .iter()
            .position(|e| *e == Event::Cmd(CMD_LD_IMG_AREA));
        let end = events.iter().position(|e| *e == Event::Cmd(CMD_LD_IMG_END));
        let dpy = events.iter().position(|e| *e == Event::Cmd(0x0034));
        let order = [luta, lisar_hi, lisar_lo, up1, ld, end, dpy]
            .into_iter()
            .collect::<Option<Vec<_>>>();
        let order = order.expect("every ESPHome stage present");
        assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
        assert_eq!(dpy_mode(&events), Some(2));
        assert_eq!(last_cmd(&events), Some(0x0034));
        assert!(!events.contains(&Event::Cmd(0x0003)));
    }

    #[test]
    fn variant_a_content_mode_is_gc16_not_gl16() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0]);
        driver(&bus)
            .update_window_esphome(
                0,
                WindowRect {
                    x: 4,
                    y: 1,
                    w: 8,
                    h: 2,
                },
                &frame(),
                Mode::GC16,
            )
            .unwrap();
        assert_eq!(dpy_mode(&bus.events()), Some(2));
        assert_ne!(dpy_mode(&bus.events()), Some(3));
    }

    #[test]
    fn variant_a_never_sends_mode_index_3() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0]);
        driver(&bus)
            .update_window_esphome(
                0,
                WindowRect {
                    x: 0,
                    y: 0,
                    w: 4,
                    h: 1,
                },
                &frame(),
                Mode::DU,
            )
            .unwrap();
        assert_eq!(dpy_mode(&bus.events()), Some(1));
        assert!(
            !bus.events()
                .iter()
                .any(|e| matches!(e, Event::Write(v) if v == &[3]))
        );
    }

    #[test]
    fn variant_b_pass_one_uses_du_and_white_load() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0]);
        driver(&bus)
            .clear_window_esphome(
                0,
                WindowRect {
                    x: 0,
                    y: 0,
                    w: 8,
                    h: 2,
                },
            )
            .unwrap();
        let events = bus.events();
        assert!(events.contains(&Event::Cmd(CMD_LD_IMG_AREA)));
        assert!(events.contains(&Event::Cmd(CMD_LD_IMG_END)));
        assert_eq!(dpy_mode(&events), Some(1));
        assert_eq!(last_cmd(&events), Some(0x0034));
    }

    #[test]
    fn variant_b_pass_two_uses_grey_setting() {
        assert_eq!(PartialGrey::Gc16.mode(), Mode::GC16);
        assert_eq!(PartialGrey::Gl16.mode(), Mode::GL16);
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0]);
        driver(&bus)
            .update_window_esphome(
                0,
                WindowRect {
                    x: 0,
                    y: 0,
                    w: 8,
                    h: 2,
                },
                &frame(),
                PartialGrey::parse("2").mode(),
            )
            .unwrap();
        assert_eq!(dpy_mode(&bus.events()), Some(2));
    }

    #[test]
    fn sleep_for_power_off_waits_lut_then_sends_sleep() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0]);
        driver(&bus).sleep_for_power_off().unwrap();
        let events = bus.events();
        assert!(events.contains(&Event::Cmd(0x0003)));
        let luta = events.windows(3).any(|w| {
            matches!(
                w,
                [Event::Cmd(0x0010), Event::Write(v), Event::Read(_)]
                    if v == &[REG_LUTAFSR]
            )
        });
        assert!(luta);
        assert_eq!(last_cmd(&events), Some(0x0003));
    }

    #[test]
    fn partial_grey_parses_two_or_three() {
        assert_eq!(PartialGrey::parse("2"), PartialGrey::Gc16);
        assert_eq!(PartialGrey::parse("3"), PartialGrey::Gl16);
        assert_eq!(PartialGrey::parse("gc16"), PartialGrey::Gc16);
    }

    #[test]
    fn alignment_example_from_the_issue() {
        assert_eq!(align_window(1342, 10, 95, 20), (1340, 10, 100, 20));
        let area = aligned_area(1342, 10, 95, 20).unwrap();
        assert_eq!(area.mirror_x().x, 432);
        assert_eq!(mirrored_x(1342, 95), 432);
    }

    #[test]
    fn ld_img_area_arg0_is_little_endian_4bpp() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0]);
        driver(&bus)
            .update_window_esphome(
                0,
                WindowRect {
                    x: 0,
                    y: 0,
                    w: 4,
                    h: 1,
                },
                &frame(),
                Mode::GC16,
            )
            .unwrap();
        let events = bus.events();
        let ld = events
            .iter()
            .position(|e| *e == Event::Cmd(CMD_LD_IMG_AREA))
            .unwrap();
        assert_eq!(events.get(ld + 1), Some(&Event::Write(vec![0x0020])));
    }
}
