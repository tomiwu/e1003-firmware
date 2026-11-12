//! Display modes and the display commands.
//!
//! The mode numbers are for the 10.3 inch panel with LUT M841.
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiBus;

use crate::Area;
use crate::driver::{DriverResult, It8951};
use crate::image::{Endian, Rotation};

/// Command: show an area from the image buffer (`DPY_AREA`).
pub const CMD_DPY_AREA: u16 = 0x0034;
/// Command: show an area from a given buffer address (`DPY_BUF_AREA`).
pub const CMD_DPY_BUF_AREA: u16 = 0x0037;

/// A waveform mode. Any `u16` is allowed, so the driver does not panic on an unknown mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode(pub u16);

impl Mode {
    /// Shortest LUT busy time for this mode on the 10.3 inch panel (issue 138, mode table).
    #[must_use]
    pub const fn waveform_min_ms(self) -> u32 {
        match self {
            Self::DU => 100,
            Self::GC16 | Self::GL16 => 260,
            _ => 0,
        }
    }

    /// Full clear, all pixels to white.
    pub const INIT: Self = Self(0);
    /// Fast black and white update.
    pub const DU: Self = Self(1);
    /// 16 gray levels, flashing update.
    pub const GC16: Self = Self(2);
    /// 16 gray levels, less flashing.
    pub const GL16: Self = Self(3);
    /// 16 gray levels with ghost reduction.
    pub const GLR16: Self = Self(4);
    /// 16 gray levels with ghost reduction, dithering.
    pub const GLD16: Self = Self(5);
    /// Fastest black and white update.
    pub const A2: Self = Self(6);
    /// Fast update with 4 gray levels.
    pub const DU4: Self = Self(7);
}

impl From<u16> for Mode {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl<SPI, CS, HRDY, D> It8951<SPI, CS, HRDY, D>
where
    SPI: SpiBus,
    CS: OutputPin,
    HRDY: InputPin<Error = CS::Error>,
    D: DelayNs,
{
    /// Shows an area of the image buffer.
    ///
    /// # Errors
    /// [`crate::driver::Error::Area`] for a bad area,
    /// [`crate::driver::Error::Transport`] on a transport fault.
    pub fn display_area(&mut self, area: Area, mode: Mode) -> DriverResult<(), SPI, CS> {
        let area = Area::new(area.x, area.y, area.w, area.h)?;
        self.transport.write_cmd(CMD_DPY_AREA)?;
        self.write_display_args(area, mode)
    }

    /// Shows an area from the buffer at `addr` in controller memory.
    ///
    /// # Errors
    /// [`crate::driver::Error::Area`] for a bad area,
    /// [`crate::driver::Error::Transport`] on a transport fault.
    pub fn display_buf_area(
        &mut self,
        area: Area,
        mode: Mode,
        addr: u32,
    ) -> DriverResult<(), SPI, CS> {
        let area = Area::new(area.x, area.y, area.w, area.h)?;
        self.transport.write_cmd(CMD_DPY_BUF_AREA)?;
        self.write_display_args(area, mode)?;
        let [a, b, c, d] = addr.to_be_bytes();
        self.transport.write_word(u16::from_be_bytes([c, d]))?;
        Ok(self.transport.write_word(u16::from_be_bytes([a, b]))?)
    }

    /// Loads an area of a 4bpp frame and then shows it.
    ///
    /// # Errors
    /// See [`It8951::load_area`] and [`It8951::display_area`].
    pub fn refresh(
        &mut self,
        addr: u32,
        area: Area,
        src: &[u8],
        endian: Endian,
        rotation: Rotation,
        mode: Mode,
    ) -> DriverResult<(), SPI, CS> {
        self.load_area(addr, area, src, endian, rotation)?;
        self.display_area(area, mode)
    }

    /// Loads an area for the panel that is mirrored on X and shows it at once.
    ///
    /// No frame goes out between `LD_IMG_END` and `DPY_AREA`, as in the reference driver.
    /// `area` is the area of the picture; the display command uses [`Area::mirror_x`].
    ///
    /// # Errors
    /// See [`It8951::load_area_mirrored`] and [`It8951::display_area`].
    pub fn update_mirrored(
        &mut self,
        addr: u32,
        area: Area,
        src: &[u8],
        mode: Mode,
    ) -> DriverResult<(), SPI, CS> {
        self.load_area_mirrored(addr, area, src)?;
        self.display_area(area.mirror_x(), mode)
    }

    fn write_display_args(&mut self, area: Area, mode: Mode) -> DriverResult<(), SPI, CS> {
        [area.x, area.y, area.w, area.h, mode.0]
            .into_iter()
            .try_for_each(|arg| self.transport.write_word(arg))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::driver::Error;
    use crate::testing::{BusCs, BusDelay, BusHrdy, BusSpi, Event, RecordingBus};
    use crate::transport::Transport;
    use crate::{AreaError, PANEL_WIDTH};
    use std::vec;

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

    const MODES: [(Mode, u16); 8] = [
        (Mode::INIT, 0),
        (Mode::DU, 1),
        (Mode::GC16, 2),
        (Mode::GL16, 3),
        (Mode::GLR16, 4),
        (Mode::GLD16, 5),
        (Mode::A2, 6),
        (Mode::DU4, 7),
    ];

    #[test]
    fn waveform_min_ms_matches_the_mode_table() {
        assert_eq!(Mode::DU.waveform_min_ms(), 100);
        assert_eq!(Mode::GC16.waveform_min_ms(), 260);
        assert_eq!(Mode::GL16.waveform_min_ms(), 260);
        assert_eq!(Mode::INIT.waveform_min_ms(), 0);
    }

    #[test]
    fn display_area_golden_per_mode() {
        for (mode, code) in MODES {
            let bus = RecordingBus::new();
            let area = Area::new(8, 3, 16, 5).unwrap();
            driver(&bus).display_area(area, mode).unwrap();
            assert_eq!(
                bus.events(),
                vec![
                    Event::Cmd(0x0034),
                    Event::Write(vec![8]),
                    Event::Write(vec![3]),
                    Event::Write(vec![16]),
                    Event::Write(vec![5]),
                    Event::Write(vec![code]),
                ]
            );
        }
    }

    #[test]
    fn display_buf_area_golden_per_mode() {
        for (mode, code) in MODES {
            let bus = RecordingBus::new();
            let area = Area::new(4, 1, 8, 2).unwrap();
            driver(&bus)
                .display_buf_area(area, mode, 0x0012_3456)
                .unwrap();
            assert_eq!(
                bus.events(),
                vec![
                    Event::Cmd(0x0037),
                    Event::Write(vec![4]),
                    Event::Write(vec![1]),
                    Event::Write(vec![8]),
                    Event::Write(vec![2]),
                    Event::Write(vec![code]),
                    Event::Write(vec![0x3456]),
                    Event::Write(vec![0x0012]),
                ]
            );
        }
    }

    #[test]
    fn unknown_mode_is_sent_as_is() {
        let bus = RecordingBus::new();
        let area = Area::new(0, 0, 4, 1).unwrap();
        driver(&bus).display_area(area, Mode::from(0xFFFF)).unwrap();
        assert_eq!(bus.events().last(), Some(&Event::Write(vec![0xFFFF])));
    }

    #[test]
    fn bad_area_is_rejected_before_any_write() {
        let bus = RecordingBus::new();
        let bad = Area {
            x: 1,
            y: 0,
            w: 4,
            h: 1,
        };
        let mut d = driver(&bus);
        assert_eq!(
            d.display_area(bad, Mode::GC16),
            Err(Error::Area(AreaError::Misaligned))
        );
        assert_eq!(
            d.display_buf_area(bad, Mode::GC16, 0),
            Err(Error::Area(AreaError::Misaligned))
        );
        assert_eq!(bus.events(), vec![]);
    }

    #[test]
    fn refresh_loads_then_shows() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0]);
        let src = vec![0x11_u8; usize::from(PANEL_WIDTH) / 2 * 2];
        let area = Area::new(0, 0, 4, 1).unwrap();
        driver(&bus)
            .refresh(0x10, area, &src, Endian::Big, Rotation::Rot0, Mode::DU)
            .unwrap();
        let events = bus.events();
        let end = events.iter().position(|e| *e == Event::Cmd(0x0022));
        let show = events.iter().position(|e| *e == Event::Cmd(0x0034));
        assert!(end.is_some() && show > end);
        assert_eq!(events.last(), Some(&Event::Write(vec![1])));
    }

    #[test]
    fn refresh_stops_when_load_fails() {
        let bus = RecordingBus::new();
        let area = Area::new(0, 0, 4, 1).unwrap();
        let result = driver(&bus).refresh(0, area, &[], Endian::Big, Rotation::Rot0, Mode::DU);
        assert_eq!(result, Err(Error::BadSource));
        assert_eq!(bus.events(), vec![]);
    }
}
