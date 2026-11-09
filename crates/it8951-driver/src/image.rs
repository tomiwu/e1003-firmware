//! 4 bits per pixel packing and the area load.
//!
//! The source is a 4bpp frame: two pixels in each byte, the left pixel in the high nibble.
//! The stride of a source row is [`FRAME_STRIDE`] bytes. The load sends the rows of an
//! [`Area`] as 16-bit words in chunks.
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiBus;

use crate::driver::{DriverResult, Error, It8951};
use crate::{Area, PANEL_WIDTH};

/// Command: start an image load into an area (`LD_IMG_AREA`).
pub const CMD_LD_IMG_AREA: u16 = 0x0021;
/// Command: end the image load (`LD_IMG_END`).
pub const CMD_LD_IMG_END: u16 = 0x0022;
/// Register: low half of the load image address (`LISAR`). The high half is at +2.
pub const REG_LISAR: u16 = 0x0208;
/// Register: LUT engine busy flags (`LUTAFSR`). Zero means idle.
pub const REG_LUTAFSR: u16 = 0x1224;

/// Bytes in one row of the source frame (4bpp).
pub const FRAME_STRIDE: usize = PANEL_WIDTH as usize / 2;
/// Default chunk size in bytes.
pub const DEFAULT_CHUNK_BYTES: usize = 4096;
/// Largest chunk size in bytes.
pub const MAX_CHUNK_BYTES: usize = 4096;
/// Pixel format code for 4bpp in the `LD_IMG_AREA` argument.
const FORMAT_4BPP: u16 = 2;
/// Most reads of `LUTAFSR` before the load gives up.
const LUT_POLLS: u32 = 1000;
const MAX_ROW_WORDS: usize = FRAME_STRIDE / 2;

/// Word byte order flag of the load (bit 8 of the first argument).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Endian {
    /// The first source byte is the low byte of the word.
    Little = 0,
    /// The first source byte is the high byte of the word.
    Big = 1,
}

/// Rotation of the load (low bits of the first argument).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotation {
    /// No rotation.
    Rot0 = 0,
    /// Rotate by 90 degrees.
    Rot90 = 1,
    /// Rotate by 180 degrees.
    Rot180 = 2,
    /// Rotate by 270 degrees.
    Rot270 = 3,
}

/// Packs one row of 4bpp bytes into words.
///
/// Each pair of source bytes makes one word. The byte order follows `endian`. The function
/// stops at the shorter of the two slices.
pub fn pack_row(src: &[u8], out: &mut [u16], endian: Endian) {
    for (pair, word) in src.as_chunks::<2>().0.iter().zip(out.iter_mut()) {
        *word = match endian {
            Endian::Big => u16::from_be_bytes(*pair),
            Endian::Little => u16::from_le_bytes(*pair),
        };
    }
}

/// Collects words and gives them out in chunks.
struct Chunker {
    words: [u16; MAX_CHUNK_BYTES / 2],
    limit: usize,
    fill: usize,
}

impl Chunker {
    fn new(chunk_bytes: usize) -> Option<Self> {
        let valid =
            chunk_bytes >= 2 && chunk_bytes.is_multiple_of(2) && chunk_bytes <= MAX_CHUNK_BYTES;
        valid.then_some(Self {
            words: [0; MAX_CHUNK_BYTES / 2],
            limit: chunk_bytes / 2,
            fill: 0,
        })
    }

    /// Adds a word. Returns the full chunk when it is full.
    fn push(&mut self, word: u16) -> Option<&[u16]> {
        *self.words.get_mut(self.fill)? = word;
        self.fill += 1;
        (self.fill == self.limit).then(|| self.take())
    }

    fn take(&mut self) -> &[u16] {
        let used = core::mem::take(&mut self.fill);
        self.words.get(..used).unwrap_or_default()
    }

    fn rest(&mut self) -> Option<&[u16]> {
        (self.fill > 0).then(|| self.take())
    }
}

impl<SPI, CS, HRDY, D> It8951<SPI, CS, HRDY, D>
where
    SPI: SpiBus,
    CS: OutputPin,
    HRDY: InputPin<Error = CS::Error>,
    D: DelayNs,
{
    /// Loads an area of a 4bpp frame with the default chunk size.
    ///
    /// # Errors
    /// See [`It8951::load_area_chunked`].
    pub fn load_area(
        &mut self,
        addr: u32,
        area: Area,
        src: &[u8],
        endian: Endian,
        rotation: Rotation,
    ) -> DriverResult<(), SPI, CS> {
        self.load_area_chunked(addr, area, src, endian, rotation, DEFAULT_CHUNK_BYTES)
    }

    /// Loads an area of a 4bpp frame into controller memory at `addr`.
    ///
    /// `src` is a full frame with a row stride of [`FRAME_STRIDE`] bytes. The driver waits
    /// for the LUT engine, sets the load address, sends `LD_IMG_AREA`, streams the rows in
    /// chunks of `chunk_bytes` bytes and sends `LD_IMG_END`.
    ///
    /// # Errors
    /// [`Error::Area`] for a bad area, [`Error::BadSource`] when `src` is too short,
    /// [`Error::BadChunk`] for a bad chunk size, [`Error::LutBusy`] when the LUT engine
    /// stays busy, [`Error::Transport`] on a transport fault.
    pub fn load_area_chunked(
        &mut self,
        addr: u32,
        area: Area,
        src: &[u8],
        endian: Endian,
        rotation: Rotation,
        chunk_bytes: usize,
    ) -> DriverResult<(), SPI, CS> {
        let area = Area::new(area.x, area.y, area.w, area.h)?;
        if src.len() < required_len(area) {
            return Err(Error::BadSource);
        }
        let mut chunker = Chunker::new(chunk_bytes).ok_or(Error::BadChunk)?;
        self.wait_lut_idle()?;
        self.set_load_address(addr)?;
        self.start_load(area, endian, rotation)?;
        self.stream_rows(area, src, endian, &mut chunker)?;
        Ok(self.transport.write_cmd(CMD_LD_IMG_END)?)
    }

    fn wait_lut_idle(&mut self) -> DriverResult<(), SPI, CS> {
        for _ in 0..LUT_POLLS {
            if self.read_reg(REG_LUTAFSR)? == 0 {
                return Ok(());
            }
        }
        Err(Error::LutBusy)
    }

    fn set_load_address(&mut self, addr: u32) -> DriverResult<(), SPI, CS> {
        let [a, b, c, d] = addr.to_be_bytes();
        self.write_reg(REG_LISAR + 2, u16::from_be_bytes([a, b]))?;
        self.write_reg(REG_LISAR, u16::from_be_bytes([c, d]))
    }

    fn start_load(
        &mut self,
        area: Area,
        endian: Endian,
        rotation: Rotation,
    ) -> DriverResult<(), SPI, CS> {
        let mode = ((endian as u16) << 8) | (FORMAT_4BPP << 4) | rotation as u16;
        self.transport.write_cmd(CMD_LD_IMG_AREA)?;
        [mode, area.x, area.y, area.w, area.h]
            .into_iter()
            .try_for_each(|arg| self.transport.write_word(arg))?;
        Ok(())
    }

    fn stream_rows(
        &mut self,
        area: Area,
        src: &[u8],
        endian: Endian,
        chunker: &mut Chunker,
    ) -> DriverResult<(), SPI, CS> {
        let row_bytes = usize::from(area.w) / 2;
        let mut row = [0_u16; MAX_ROW_WORDS];
        for line in 0..usize::from(area.h) {
            let start = (usize::from(area.y) + line) * FRAME_STRIDE + usize::from(area.x) / 2;
            let bytes = src.get(start..start + row_bytes).unwrap_or_default();
            pack_row(bytes, &mut row, endian);
            for word in row.iter().take(row_bytes / 2) {
                if let Some(chunk) = chunker.push(*word) {
                    self.transport.write_words(chunk)?;
                }
            }
        }
        if let Some(chunk) = chunker.rest() {
            self.transport.write_words(chunk)?;
        }
        Ok(())
    }
}

fn required_len(area: Area) -> usize {
    let last_row = usize::from(area.y) + usize::from(area.h) - 1;
    last_row * FRAME_STRIDE + usize::from(area.x) / 2 + usize::from(area.w) / 2
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::driver::Error;
    use crate::testing::{BusCs, BusDelay, BusHrdy, BusSpi, Event, MockError, RecordingBus};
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
        (0..FRAME_STRIDE * 8)
            .map(|i| u8::try_from(i % 251).unwrap())
            .collect()
    }

    fn data_words(events: &[Event]) -> Vec<u16> {
        events
            .iter()
            .skip_while(|e| **e != Event::Cmd(CMD_LD_IMG_AREA))
            .skip(6)
            .filter_map(|e| match e {
                Event::Write(w) => Some(w.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    #[test]
    fn pack_row_big_and_little() {
        let src = [0x12, 0x34, 0xAB, 0xCD];
        let mut out = [0_u16; 2];
        pack_row(&src, &mut out, Endian::Big);
        assert_eq!(out, [0x1234, 0xABCD]);
        pack_row(&src, &mut out, Endian::Little);
        assert_eq!(out, [0x3412, 0xCDAB]);
    }

    #[test]
    fn pack_row_stops_at_shorter_slice() {
        let mut out = [0xFFFF_u16; 3];
        pack_row(&[1, 2, 3], &mut out, Endian::Big);
        assert_eq!(out, [0x0102, 0xFFFF, 0xFFFF]);
    }

    proptest::proptest! {
        #[test]
        fn pack_round_trips(bytes in proptest::collection::vec(0..=255_u8, 0..64), big: bool) {
            let endian = if big { Endian::Big } else { Endian::Little };
            let n = bytes.len() / 2;
            let mut out = vec![0_u16; n];
            pack_row(&bytes, &mut out, endian);
            let back: Vec<u8> = out
                .iter()
                .flat_map(|w| if big { w.to_be_bytes() } else { w.to_le_bytes() })
                .collect();
            proptest::prop_assert_eq!(&back[..], &bytes[..n * 2]);
        }

        #[test]
        fn left_pixel_is_high_nibble(a in 0..16_u8, b in 0..16_u8, c in 0..16_u8, d in 0..16_u8) {
            let mut out = [0_u16];
            pack_row(&[a << 4 | b, c << 4 | d], &mut out, Endian::Big);
            let w = out[0];
            proptest::prop_assert_eq!(
                [(w >> 12) as u8, (w >> 8 & 15) as u8, (w >> 4 & 15) as u8, (w & 15) as u8],
                [a, b, c, d]
            );
        }
    }

    #[test]
    fn golden_8x2_area() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0]);
        let src = frame();
        let area = Area::new(4, 1, 8, 2).unwrap();
        driver(&bus)
            .load_area(0x0012_3456, area, &src, Endian::Big, Rotation::Rot0)
            .unwrap();
        let row = |r: usize| {
            let s = (1 + r) * FRAME_STRIDE + 2;
            vec![
                u16::from_be_bytes([src[s], src[s + 1]]),
                u16::from_be_bytes([src[s + 2], src[s + 3]]),
            ]
        };
        let mut data = row(0);
        data.extend(row(1));
        assert_eq!(
            bus.events(),
            vec![
                Event::Cmd(0x0010),
                Event::Write(vec![0x1224]),
                Event::Read(vec![0]),
                Event::Cmd(0x0011),
                Event::Write(vec![0x020A]),
                Event::Write(vec![0x0012]),
                Event::Cmd(0x0011),
                Event::Write(vec![0x0208]),
                Event::Write(vec![0x3456]),
                Event::Cmd(0x0021),
                Event::Write(vec![0x0120]),
                Event::Write(vec![4]),
                Event::Write(vec![1]),
                Event::Write(vec![8]),
                Event::Write(vec![2]),
                Event::Write(data),
                Event::Cmd(0x0022),
            ]
        );
    }

    #[test]
    fn little_endian_and_rotation_in_argument() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0]);
        let area = Area::new(0, 0, 4, 1).unwrap();
        driver(&bus)
            .load_area(0, area, &frame(), Endian::Little, Rotation::Rot270)
            .unwrap();
        assert!(bus.events().contains(&Event::Write(vec![0x0023])));
    }

    #[test]
    fn chunk_boundaries_for_full_rows() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0]);
        let src = frame();
        let area = Area::new(0, 0, PANEL_WIDTH, 8).unwrap();
        driver(&bus)
            .load_area(0, area, &src, Endian::Big, Rotation::Rot0)
            .unwrap();
        let events = bus.events();
        let lens: Vec<usize> = events
            .iter()
            .skip_while(|e| **e != Event::Cmd(CMD_LD_IMG_AREA))
            .skip(6)
            .filter_map(|e| {
                if let Event::Write(w) = e {
                    Some(w.len())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(lens, vec![2048, 1696]);
        let expected: Vec<u16> = src
            .chunks(2)
            .map(|p| u16::from_be_bytes([p[0], p[1]]))
            .collect();
        assert_eq!(data_words(&events), expected);
    }

    #[test]
    fn small_chunk_splits_rows() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0]);
        let area = Area::new(0, 0, 8, 2).unwrap();
        driver(&bus)
            .load_area_chunked(0, area, &frame(), Endian::Big, Rotation::Rot0, 6)
            .unwrap();
        let sizes: Vec<usize> = bus
            .events()
            .iter()
            .skip_while(|e| **e != Event::Cmd(CMD_LD_IMG_AREA))
            .skip(6)
            .filter_map(|e| {
                if let Event::Write(w) = e {
                    Some(w.len())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(sizes, vec![3, 1]);
    }

    #[test]
    fn bad_inputs_send_nothing() {
        let bus = RecordingBus::new();
        let good = Area::new(0, 0, 4, 1).unwrap();
        let mut d = driver(&bus);
        let bad_area = Area {
            x: 1,
            y: 0,
            w: 4,
            h: 1,
        };
        assert_eq!(
            d.load_area(0, bad_area, &frame(), Endian::Big, Rotation::Rot0),
            Err(Error::Area(crate::AreaError::Misaligned))
        );
        assert_eq!(
            d.load_area(0, good, &[0; 1], Endian::Big, Rotation::Rot0),
            Err(Error::BadSource)
        );
        for chunk in [0, 3, MAX_CHUNK_BYTES + 2] {
            assert_eq!(
                d.load_area_chunked(0, good, &frame(), Endian::Big, Rotation::Rot0, chunk),
                Err(Error::BadChunk)
            );
        }
        assert_eq!(bus.events(), Vec::<Event>::new());
    }

    #[test]
    fn busy_lut_gives_error() {
        let bus = RecordingBus::new();
        bus.script_reads(&[1; 1000]);
        let area = Area::new(0, 0, 4, 1).unwrap();
        assert_eq!(
            driver(&bus).load_area(0, area, &frame(), Endian::Big, Rotation::Rot0),
            Err(Error::LutBusy)
        );
    }

    #[test]
    fn lut_busy_then_idle_continues() {
        let bus = RecordingBus::new();
        bus.script_reads(&[3, 0]);
        let area = Area::new(0, 0, 4, 1).unwrap();
        driver(&bus)
            .load_area(0, area, &frame(), Endian::Big, Rotation::Rot0)
            .unwrap();
    }

    #[test]
    fn transport_fault_is_reported() {
        let bus = RecordingBus::new();
        bus.fail_spi(true);
        let area = Area::new(0, 0, 4, 1).unwrap();
        let err = driver(&bus)
            .load_area(0, area, &frame(), Endian::Big, Rotation::Rot0)
            .unwrap_err();
        assert_eq!(
            err,
            Error::Transport(crate::transport::Error::Spi(MockError))
        );
    }

    #[test]
    fn chunker_edge_cases() {
        let mut c = Chunker::new(4).unwrap();
        assert!(c.rest().is_none());
        assert!(c.push(1).is_none());
        assert_eq!(c.push(2), Some(&[1, 2][..]));
        assert!(c.push(3).is_none());
        assert_eq!(c.rest(), Some(&[3][..]));
        c.fill = c.words.len();
        assert!(c.push(9).is_none());
    }
}
