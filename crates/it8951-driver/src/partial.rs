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

    /// Loads every area, then starts every display, then waits once (issue 214).
    ///
    /// Non-overlapping areas can run LUTs at the same time. Does not send `SLEEP`.
    ///
    /// # Errors
    /// See [`Self::load_areas_esphome`] and [`Self::display_areas_esphome`].
    pub fn load_then_display_areas_esphome(
        &mut self,
        addr: u32,
        areas: &[(WindowRect, Mode)],
        src: &[u8],
    ) -> DriverResult<crate::power::LutTiming, SPI, CS> {
        self.load_areas_esphome(addr, areas, src)?;
        self.display_areas_esphome(areas)
    }

    /// Loads every area with [`Self::load_area_mirrored_esphome`]. The firmware times this
    /// half of a tap on its own (issue 231).
    ///
    /// # Errors
    /// [`crate::driver::Error::BadSource`] when `src` is not a full frame, or a load error.
    pub fn load_areas_esphome(
        &mut self,
        addr: u32,
        areas: &[(WindowRect, Mode)],
        src: &[u8],
    ) -> DriverResult<(), SPI, CS> {
        if src.len() < FULL_FRAME_BYTES {
            return Err(crate::driver::Error::BadSource);
        }
        for &(rect, _) in areas {
            let area = aligned_area(rect.x, rect.y, rect.w, rect.h)?;
            self.load_area_mirrored_esphome(addr, area, src)?;
        }
        Ok(())
    }

    /// Starts the display of every loaded area, then waits once for the slowest mode.
    ///
    /// # Errors
    /// See [`Self::display_area`] and [`Self::wait_display_done`].
    pub fn display_areas_esphome(
        &mut self,
        areas: &[(WindowRect, Mode)],
    ) -> DriverResult<crate::power::LutTiming, SPI, CS> {
        let mut wait_mode = Mode::DU;
        for &(rect, mode) in areas {
            let area = aligned_area(rect.x, rect.y, rect.w, rect.h)?;
            self.display_area(area.mirror_x(), mode)?;
            if mode.waveform_min_ms() >= wait_mode.waveform_min_ms() {
                wait_mode = mode;
            }
        }
        self.wait_display_done(wait_mode)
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
        // LUTAFSR idle. UP1SR+2 is written with the kept value and not read (issue 268).
        bus.script_reads(&[0]);
        driver(&bus)
            .update_window_esphome(
                0x1234_5678,
                WindowRect::new(0, 0, 8, 2),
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
                [Event::Cmd(0x0011), Event::Write(a), Event::Write(v)]
                    if a == &[REG_UP1SR_HIGH] && v == &[0x0020]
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
            .update_window_esphome(0, WindowRect::new(4, 1, 8, 2), &frame(), Mode::GC16)
            .unwrap();
        assert_eq!(dpy_mode(&bus.events()), Some(2));
    }

    #[test]
    fn variant_a_never_sends_mode_index_3() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0]);
        driver(&bus)
            .update_window_esphome(0, WindowRect::new(0, 0, 4, 1), &frame(), Mode::DU)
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
            .clear_window_esphome(0, WindowRect::new(0, 0, 8, 2))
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
                WindowRect::new(0, 0, 8, 2),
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
    fn mirrored_x_matches_aligned_mirror() {
        assert_eq!(mirrored_x(1342, 95), 432);
        assert_eq!(aligned_area(1342, 10, 95, 20).unwrap().mirror_x().x, 432);
    }

    #[test]
    fn ld_img_area_arg0_is_little_endian_4bpp() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0]);
        driver(&bus)
            .update_window_esphome(0, WindowRect::new(0, 0, 4, 1), &frame(), Mode::GC16)
            .unwrap();
        let events = bus.events();
        let ld = events
            .iter()
            .position(|e| *e == Event::Cmd(CMD_LD_IMG_AREA))
            .unwrap();
        assert_eq!(events.get(ld + 1), Some(&Event::Write(vec![0x0020])));
    }

    #[test]
    fn parallel_path_is_load_load_display_display_then_one_wait() {
        let bus = RecordingBus::new();
        // Two loads: each needs LUTAFSR idle; the wait reads LUTAFSR as 0.
        bus.script_reads(&[0, 0]);
        let areas = [
            (WindowRect::new(0, 0, 8, 2), Mode::GC16),
            (WindowRect::new(16, 4, 8, 2), Mode::GC16),
        ];
        driver(&bus)
            .load_then_display_areas_esphome(0, &areas, &frame())
            .unwrap();
        let events = bus.events();
        let loads: Vec<_> = events
            .iter()
            .enumerate()
            .filter_map(|(i, e)| (*e == Event::Cmd(CMD_LD_IMG_AREA)).then_some(i))
            .collect();
        let displays: Vec<_> = events
            .iter()
            .enumerate()
            .filter_map(|(i, e)| (*e == Event::Cmd(0x0034)).then_some(i))
            .collect();
        assert_eq!(loads.len(), 2, "two loads");
        assert_eq!(displays.len(), 2, "two displays");
        assert!(loads[0] < loads[1], "loads in order");
        assert!(loads[1] < displays[0], "all loads before first display");
        assert!(displays[0] < displays[1], "displays in order");
        let wait_after = events[displays[1]..].windows(3).any(|w| {
            matches!(
                w,
                [Event::Cmd(0x0010), Event::Write(v), Event::Read(_)] if v == &[REG_LUTAFSR]
            )
        });
        assert!(wait_after, "one wait after the displays");
        assert!(
            !events.contains(&Event::Cmd(0x0003)),
            "no SLEEP while busy or after"
        );
    }

    #[test]
    fn load_and_display_halves_give_the_combined_sequence() {
        let areas = [
            (WindowRect::new(0, 0, 8, 2), Mode::GC16),
            (WindowRect::new(16, 4, 8, 2), Mode::DU),
        ];
        let reads = [0, 0, 0];
        let combined = RecordingBus::new();
        combined.script_reads(&reads);
        driver(&combined)
            .load_then_display_areas_esphome(0, &areas, &frame())
            .unwrap();
        let split = RecordingBus::new();
        split.script_reads(&reads);
        let mut d = driver(&split);
        d.load_areas_esphome(0, &areas, &frame()).unwrap();
        d.display_areas_esphome(&areas).unwrap();
        assert_eq!(split.events(), combined.events());
        assert_eq!(
            driver(&RecordingBus::new()).load_areas_esphome(0, &areas, &[]),
            Err(crate::driver::Error::BadSource)
        );
    }

    /// Settle cost of a W-like tap (issue 268): 5 areas, about 750 kB, one GC16 waveform of
    /// 1000 ms with the default 10 ms LUT poll.
    #[test]
    fn settle_delays_add_less_than_5_ms_to_a_tap() {
        let areas = [
            (WindowRect::new(752, 132, 1120, 1000), Mode::GC16),
            (WindowRect::new(752, 1140, 1120, 200), Mode::GC16),
            (WindowRect::new(752, 1340, 1120, 64), Mode::GC16),
            (WindowRect::new(0, 100, 744, 60), Mode::GC16),
            (WindowRect::new(0, 200, 744, 60), Mode::GC16),
        ];
        let bytes: usize = areas
            .iter()
            .map(|(r, _)| usize::from(r.w) / 2 * usize::from(r.h))
            .sum();
        assert!((740_000..760_000).contains(&bytes), "{bytes}");
        let bus = RecordingBus::new();
        let mut reads = vec![0_u16; areas.len()];
        reads.extend([1_u16; 100]);
        bus.script_reads(&reads);
        let mut d = driver(&bus);
        d.load_areas_esphome(0, &areas, &frame()).unwrap();
        let load_us = d.bus_settle_total_us();
        d.display_areas_esphome(&areas).unwrap();
        let tap_us = d.bus_settle_total_us();
        assert_eq!((load_us, tap_us), (1_940, 6_320));
        // Load: 94 pixel chunks and 5 x 20 register and command frames, 10 us each.
        // Display: 5 x 6 frames. Wait: 102 LUT polls of 40 us (3 frames and the read
        // preamble). The polls run while the waveform runs; only the last one adds latency.
        let display_us = 5 * 6 * 10;
        let poll_us = 4 * 10;
        assert_eq!(tap_us - load_us - display_us, 102 * poll_us);
        let added_latency_us = load_us + display_us + poll_us;
        assert_eq!(added_latency_us, 2_280);
        assert!(added_latency_us < 5_000);
    }
}
