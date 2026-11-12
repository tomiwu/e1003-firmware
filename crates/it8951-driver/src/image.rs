//! 4 bits per pixel packing and the area load.
//!
//! The source is a 4bpp frame: two pixels in each byte, the left pixel in the high nibble.
//! The stride of a source row is [`FRAME_STRIDE`] bytes. The load sends the rows of an
//! [`Area`] as 16-bit words in chunks.
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::SpiBus;

use crate::driver::{DriverResult, Error, It8951};
use crate::{Area, PANEL_HEIGHT, PANEL_WIDTH};

/// Command: start an image load into an area (`LD_IMG_AREA`).
pub const CMD_LD_IMG_AREA: u16 = 0x0021;
/// Command: end the image load (`LD_IMG_END`).
pub const CMD_LD_IMG_END: u16 = 0x0022;
/// Register: low half of the load image address (`LISAR`). The high half is at +2.
pub const REG_LISAR: u16 = 0x0208;
/// Register: high half of `UP1SR` (`UP1SR+2`). Bit 2 turns on the 1bpp image mode.
pub const REG_UP1SR_HIGH: u16 = 0x113A;
/// Bit of [`REG_UP1SR_HIGH`] for the 1bpp image mode.
pub const UP1SR_1BPP_BIT: u16 = 1 << 2;
/// Command: start a read of controller memory (`MEM_BST_RD_T`).
pub const CMD_MEM_BST_RD_T: u16 = 0x0012;
/// Command: read the data of a started memory read (`MEM_BST_RD_S`).
pub const CMD_MEM_BST_RD_S: u16 = 0x0013;
/// Command: start a burst write to controller memory (`MEM_BST_WR`). The driver never sends it.
pub const CMD_MEM_BST_WR: u16 = 0x0014;
/// Command: end a memory burst (`MEM_BST_END`).
pub const CMD_MEM_BST_END: u16 = 0x0015;
/// Register: LUT engine busy flags (`LUTAFSR`). Zero means idle.
pub const REG_LUTAFSR: u16 = 0x1224;

/// Bytes in one row of the source frame (4bpp).
pub const FRAME_STRIDE: usize = PANEL_WIDTH as usize / 2;
/// Largest chunk size in bytes.
pub const MAX_CHUNK_BYTES: usize = 8192;
/// Default chunk size in bytes (the largest size).
pub const DEFAULT_CHUNK_BYTES: usize = MAX_CHUNK_BYTES;
/// Bytes in one full 4bpp frame.
pub const FULL_FRAME_BYTES: usize = FRAME_STRIDE * PANEL_HEIGHT as usize;
/// Pixel format code for 4bpp in the `LD_IMG_AREA` argument.
const FORMAT_4BPP: u16 = 2;
/// Most reads of `LUTAFSR` before the load gives up (1 ms steps).
const LUT_POLLS: u32 = 1000;
/// Time in milliseconds of the pause after each chunk and after each busy LUT poll.
const YIELD_MS: u32 = 1;
/// `ESPHome` poll before a load (`LUTAFSR` wait).
pub const ESPHOME_LUT_POLL_MS: u32 = 10;
/// `ESPHome` limit before a load gives up.
pub const ESPHOME_LUT_LIMIT_MS: u32 = 30_000;
/// Most words in one source row.
const MAX_ROW_WORDS: usize = FRAME_STRIDE / 2;

/// How a load waits on `LUTAFSR` and whether it yields between SPI chunks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoadPace {
    /// 1 ms LUT poll and a short pause after each chunk (legacy path).
    Yielding,
    /// `ESPHome`: 10 ms LUT poll, no pause between chunks.
    EspHome,
}

impl LoadPace {
    const fn yield_after_chunk(self) -> bool {
        matches!(self, Self::Yielding)
    }
}

/// True when `chunk_bytes` is an even size in `2..=`[`MAX_CHUNK_BYTES`].
#[must_use]
fn chunk_size_ok(chunk_bytes: usize) -> bool {
    chunk_bytes >= 2 && chunk_bytes.is_multiple_of(2) && chunk_bytes <= MAX_CHUNK_BYTES
}

/// Number of SPI data chunks for `byte_count` bytes at `chunk_bytes`.
///
/// Returns [`None`] when `chunk_bytes` is zero, odd or larger than [`MAX_CHUNK_BYTES`].
#[must_use]
pub fn plan_chunks(byte_count: usize, chunk_bytes: usize) -> Option<usize> {
    if !chunk_size_ok(chunk_bytes) {
        return None;
    }
    Some(byte_count.div_ceil(chunk_bytes))
}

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

/// How a load packs and places the rows.
#[derive(Clone, Copy)]
struct Layout {
    endian: Endian,
    rotation: Rotation,
    mirror: bool,
}

/// Packs one row of 4bpp bytes into words for a panel that is mirrored on X.
///
/// The pairs of source bytes go out in reverse order. Each pair makes one word with the
/// first byte as high byte. With the [`Endian::Little`] flag of the load, the controller reads
/// the nibbles of the word from the low end, so the whole row is mirrored pixel by pixel.
pub fn pack_row_mirrored(src: &[u8], out: &mut [u16]) {
    for (pair, word) in src.as_chunks::<2>().0.iter().rev().zip(out.iter_mut()) {
        *word = u16::from_be_bytes(*pair);
    }
}

/// Writes the two source bytes of one word in the wire order of `layout` (issue 231).
///
/// The wire carries each word high byte first. [`Endian::Big`] and the mirrored path keep
/// the source order. [`Endian::Little`] swaps the two bytes.
fn wire_pair(pair: [u8; 2], layout: Layout) -> [u8; 2] {
    match (layout.mirror, layout.endian) {
        (false, Endian::Little) => [pair[1], pair[0]],
        _ => pair,
    }
}

/// Collects wire bytes and gives them out in chunks.
struct Chunker {
    bytes: [u8; MAX_CHUNK_BYTES],
    limit: usize,
    fill: usize,
}

impl Chunker {
    fn new(chunk_bytes: usize) -> Option<Self> {
        if !chunk_size_ok(chunk_bytes) {
            return None;
        }
        Some(Self {
            bytes: [0; MAX_CHUNK_BYTES],
            limit: chunk_bytes,
            fill: 0,
        })
    }

    /// Adds the two bytes of one word. Returns the full chunk when it is full.
    fn push(&mut self, pair: [u8; 2]) -> Option<&[u8]> {
        let slot = self.bytes.get_mut(self.fill..self.fill + 2)?;
        slot.copy_from_slice(&pair);
        self.fill += 2;
        (self.fill == self.limit).then(|| self.take())
    }

    fn take(&mut self) -> &[u8] {
        let used = core::mem::take(&mut self.fill);
        self.bytes.get(..used).unwrap_or_default()
    }

    fn rest(&mut self) -> Option<&[u8]> {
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
    /// `src` is a full frame with a row stride of [`FRAME_STRIDE`] bytes. The driver waits for
    /// the LUT engine, sets the load address, clears the 1bpp mode bit, sends
    /// `LD_IMG_AREA`, streams the rows in chunks of `chunk_bytes` bytes and sends
    /// `LD_IMG_END`.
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
        let layout = Layout {
            endian,
            rotation,
            mirror: false,
        };
        self.load_layout(addr, area, src, layout, chunk_bytes, LoadPace::Yielding)
    }

    /// Loads an area for a panel that is mirrored on X, with the default chunk size.
    ///
    /// `area` is the area of the picture. The data goes to the mirrored area
    /// ([`Area::mirror_x`]) with the [`Endian::Little`] flag and the row order of
    /// [`pack_row_mirrored`]. Show the result with `display_area(area.mirror_x(), ..)`.
    ///
    /// # Errors
    /// See [`It8951::load_area_chunked`].
    pub fn load_area_mirrored(
        &mut self,
        addr: u32,
        area: Area,
        src: &[u8],
    ) -> DriverResult<(), SPI, CS> {
        let layout = Layout {
            endian: Endian::Little,
            rotation: Rotation::Rot0,
            mirror: true,
        };
        self.load_layout(
            addr,
            area,
            src,
            layout,
            DEFAULT_CHUNK_BYTES,
            LoadPace::Yielding,
        )
    }

    /// Loads a mirrored area with the `ESPHome` idle wait and no yield between chunks.
    ///
    /// # Errors
    /// Same as [`Self::load_area_mirrored`].
    pub fn load_area_mirrored_esphome(
        &mut self,
        addr: u32,
        area: Area,
        src: &[u8],
    ) -> DriverResult<(), SPI, CS> {
        let layout = Layout {
            endian: Endian::Little,
            rotation: Rotation::Rot0,
            mirror: true,
        };
        self.load_layout(
            addr,
            area,
            src,
            layout,
            DEFAULT_CHUNK_BYTES,
            LoadPace::EspHome,
        )
    }

    /// Loads a solid white (`0xF`) mirrored area for variant B pass 1.
    ///
    /// # Errors
    /// [`Error::Area`] for a bad area or [`Error::Transport`] on a transport fault.
    pub fn load_white_mirrored_esphome(
        &mut self,
        addr: u32,
        area: Area,
    ) -> DriverResult<(), SPI, CS> {
        let area = self.begin_esphome_mirrored_load(addr, area)?;
        self.stream_white(area)?;
        Ok(self.transport.write_cmd(CMD_LD_IMG_END)?)
    }

    fn load_layout(
        &mut self,
        addr: u32,
        area: Area,
        src: &[u8],
        layout: Layout,
        chunk_bytes: usize,
        pace: LoadPace,
    ) -> DriverResult<(), SPI, CS> {
        let area = Area::new(area.x, area.y, area.w, area.h)?;
        if src.len() < required_len(area) {
            return Err(Error::BadSource);
        }
        let mut chunker = Chunker::new(chunk_bytes).ok_or(Error::BadChunk)?;
        match pace {
            LoadPace::Yielding => self.wait_lut_idle()?,
            LoadPace::EspHome => self.wait_lut_idle_esphome()?,
        }
        self.set_load_address(addr)?;
        self.clear_1bpp_mode()?;
        let target = if layout.mirror { area.mirror_x() } else { area };
        self.start_load(target, layout.endian, layout.rotation)?;
        self.stream_rows(area, src, layout, &mut chunker, pace.yield_after_chunk())?;
        Ok(self.transport.write_cmd(CMD_LD_IMG_END)?)
    }

    /// Waits for idle LUT, sets LISAR, clears 1bpp, starts a mirrored little-endian load.
    fn begin_esphome_mirrored_load(
        &mut self,
        addr: u32,
        area: Area,
    ) -> DriverResult<Area, SPI, CS> {
        let area = Area::new(area.x, area.y, area.w, area.h)?;
        self.wait_lut_idle_esphome()?;
        self.set_load_address(addr)?;
        self.clear_1bpp_mode()?;
        self.start_load(area.mirror_x(), Endian::Little, Rotation::Rot0)?;
        Ok(area)
    }

    /// Waits until `LUTAFSR` is 0 with a 10 ms step and a 30 s limit (`ESPHome` e05291c).
    ///
    /// # Errors
    /// [`Error::LutBusy`] when the engine stays busy, or [`Error::Transport`] on a fault.
    pub fn wait_lut_idle_esphome(&mut self) -> DriverResult<(), SPI, CS> {
        let max_polls = ESPHOME_LUT_LIMIT_MS / ESPHOME_LUT_POLL_MS;
        for _ in 0..max_polls {
            if self.read_reg(REG_LUTAFSR)? == 0 {
                return Ok(());
            }
            self.transport.delay_ms(ESPHOME_LUT_POLL_MS);
        }
        Err(Error::LutBusy)
    }

    /// Clears bit 2 of `UP1SR+2`. A set bit makes the controller read the 4bpp data as 1bpp.
    fn clear_1bpp_mode(&mut self) -> DriverResult<(), SPI, CS> {
        let value = self.read_reg(REG_UP1SR_HIGH)?;
        self.write_reg(REG_UP1SR_HIGH, value & !UP1SR_1BPP_BIT)
    }

    /// Reads the load address back from `LISAR+2` (high half) and `LISAR` (low half).
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault.
    pub fn read_load_address(&mut self) -> DriverResult<u32, SPI, CS> {
        let high = self.read_reg(REG_LISAR + 2)?;
        let low = self.read_reg(REG_LISAR)?;
        Ok((u32::from(high) << 16) | u32::from(low))
    }

    /// Reads words from controller memory at `addr` with a memory burst.
    ///
    /// # Errors
    /// [`Error::Transport`] on a transport fault.
    pub fn read_memory(&mut self, addr: u32, out: &mut [u16]) -> DriverResult<(), SPI, CS> {
        let [a, b, c, d] = addr.to_be_bytes();
        let count = u32::try_from(out.len()).unwrap_or(u32::MAX);
        let [n3, n2, n1, n0] = count.to_be_bytes();
        self.transport.write_cmd(CMD_MEM_BST_RD_T)?;
        [
            u16::from_be_bytes([c, d]),
            u16::from_be_bytes([a, b]),
            u16::from_be_bytes([n1, n0]),
            u16::from_be_bytes([n3, n2]),
        ]
        .into_iter()
        .try_for_each(|arg| self.transport.write_word(arg))?;
        self.transport.write_cmd(CMD_MEM_BST_RD_S)?;
        self.transport.read_words(out)?;
        Ok(self.transport.write_cmd(CMD_MEM_BST_END)?)
    }

    fn wait_lut_idle(&mut self) -> DriverResult<(), SPI, CS> {
        for _ in 0..LUT_POLLS {
            if self.read_reg(REG_LUTAFSR)? == 0 {
                return Ok(());
            }
            self.transport.delay_ms(YIELD_MS);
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

    /// Streams the rows of `area` as wire bytes. Each source byte is copied once (issue 231).
    fn stream_rows(
        &mut self,
        area: Area,
        src: &[u8],
        layout: Layout,
        chunker: &mut Chunker,
        pause: bool,
    ) -> DriverResult<(), SPI, CS> {
        let row_bytes = usize::from(area.w) / 2;
        for line in 0..usize::from(area.h) {
            let start = (usize::from(area.y) + line) * FRAME_STRIDE + usize::from(area.x) / 2;
            let row = src.get(start..start + row_bytes).unwrap_or_default();
            let pairs = row.as_chunks::<2>().0;
            if layout.mirror {
                self.push_pairs(pairs.iter().rev(), layout, chunker, pause)?;
            } else {
                self.push_pairs(pairs.iter(), layout, chunker, pause)?;
            }
        }
        match chunker.rest() {
            Some(chunk) => self.send_chunk(chunk, pause),
            None => Ok(()),
        }
    }

    /// Adds the word pairs to the chunk and sends each full chunk.
    fn push_pairs<'s>(
        &mut self,
        pairs: impl Iterator<Item = &'s [u8; 2]>,
        layout: Layout,
        chunker: &mut Chunker,
        pause: bool,
    ) -> DriverResult<(), SPI, CS> {
        for pair in pairs {
            if let Some(chunk) = chunker.push(wire_pair(*pair, layout)) {
                self.send_chunk(chunk, pause)?;
            }
        }
        Ok(())
    }

    fn send_chunk(&mut self, chunk: &[u8], pause: bool) -> DriverResult<(), SPI, CS> {
        self.transport.write_wire_bytes(chunk)?;
        if pause {
            self.transport.delay_ms(YIELD_MS);
        }
        Ok(())
    }

    /// Streams solid white words (`0xFFFF`) for a mirrored 4 bpp area (variant B pass 1).
    fn stream_white(&mut self, area: Area) -> DriverResult<(), SPI, CS> {
        let row_words = usize::from(area.w) / 4;
        let total = row_words.saturating_mul(usize::from(area.h));
        let white = [0xFFFF_u16; MAX_ROW_WORDS];
        let mut left = total;
        while left > 0 {
            let n = left.min(MAX_ROW_WORDS);
            let chunk = white.get(..n).unwrap_or(&white);
            self.transport.write_words(chunk)?;
            left = left.saturating_sub(chunk.len());
        }
        Ok(())
    }

    /// Reads four words of the first row of a mirrored load from controller memory and
    /// compares them with the [`memory_word`] model. Call it after the waveform is done, not
    /// between `LD_IMG_END` and the display command.
    ///
    /// # Errors
    /// [`Error::Area`] for a bad area, [`Error::BadSource`] when `src` is too short,
    /// [`Error::Transport`] on a transport fault.
    pub fn probe_mirrored_load(
        &mut self,
        addr: u32,
        area: Area,
        src: &[u8],
    ) -> DriverResult<[Probe; PROBES], SPI, CS> {
        let area = Area::new(area.x, area.y, area.w, area.h)?;
        if src.len() < required_len(area) {
            return Err(Error::BadSource);
        }
        let target = area.mirror_x();
        let row = addr + u32::from(area.y) * u32::from(PANEL_WIDTH);
        let mut probes = [Probe::default(); PROBES];
        for (probe, offset) in probes.iter_mut().zip(probe_offsets(area.w)) {
            let pixel = target.x + offset;
            let mut got = [0_u16];
            self.read_memory(row + u32::from(pixel), &mut got)?;
            *probe = Probe {
                pixel,
                expected: memory_word(src, area, pixel),
                got: got.first().copied().unwrap_or_default(),
            };
        }
        Ok(probes)
    }
}

/// Number of words that a readback probe compares.
pub const PROBES: usize = 4;

/// One word of a readback: its panel pixel, the word that the memory must hold and the word
/// that the controller memory holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Probe {
    /// Panel x of the first of the two pixels in the word.
    pub pixel: u16,
    /// The word of the [`memory_word`] model.
    pub expected: u16,
    /// The word that the memory read returned.
    pub got: u16,
}

/// The even offsets in the row of the probed words: first, one quarter, one half and last.
fn probe_offsets(width: u16) -> [u16; PROBES] {
    [0, width / 4, width / 2, width.saturating_sub(2)].map(|x| x & !1)
}

/// The word that controller memory holds at panel pixel `panel_x` of the first row of a
/// mirrored load of `area` (see [`It8951::load_area_mirrored`]).
///
/// The controller keeps 8 bits for each pixel, with the grey level in the high nibble. The
/// byte address of panel pixel `x` in row `y` is `img_addr + y * PANEL_WIDTH + x`. The word
/// at that address holds pixel `x` in the low byte and pixel `x + 1` in the high byte.
#[must_use]
pub fn memory_word(src: &[u8], area: Area, panel_x: u16) -> u16 {
    let target = area.mirror_x();
    let level = |x: u16| {
        let offset = x.saturating_sub(target.x);
        let source_x = area.x + area.w.saturating_sub(1).saturating_sub(offset);
        u16::from(source_pixel(src, source_x, area.y)) << 4
    };
    level(panel_x) | (level(panel_x.saturating_add(1)) << 8)
}

/// The grey level of the source pixel at `x`, `y` (0 when `src` is too short).
fn source_pixel(src: &[u8], x: u16, y: u16) -> u8 {
    let at = usize::from(y) * FRAME_STRIDE + usize::from(x) / 2;
    let byte = src.get(at).copied().unwrap_or(0);
    if x.is_multiple_of(2) {
        byte >> 4
    } else {
        byte & 0x0F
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
    use crate::PANEL_HEIGHT;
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

    fn chunk_lens(events: &[Event]) -> Vec<usize> {
        events
            .iter()
            .skip_while(|e| **e != Event::Cmd(CMD_LD_IMG_AREA))
            .skip(6)
            .filter_map(|e| match e {
                Event::Write(w) => Some(w.len()),
                _ => None,
            })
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
        bus.script_reads(&[0, 0x0004]);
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
                Event::Cmd(0x0010),
                Event::Write(vec![0x113A]),
                Event::Read(vec![0x0004]),
                Event::Cmd(0x0011),
                Event::Write(vec![0x113A]),
                Event::Write(vec![0x0000]),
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
    fn plan_chunks_for_a_full_frame_at_the_transfer_size() {
        assert_eq!(FRAME_STRIDE, 936);
        assert_eq!(PANEL_HEIGHT, 1404);
        assert_eq!(FULL_FRAME_BYTES, 936 * 1404);
        assert_eq!(DEFAULT_CHUNK_BYTES, MAX_CHUNK_BYTES);
        assert_eq!(MAX_CHUNK_BYTES, 8192);
        assert_eq!(FULL_FRAME_BYTES.div_ceil(DEFAULT_CHUNK_BYTES), 161);
        assert_eq!(
            plan_chunks(FULL_FRAME_BYTES, DEFAULT_CHUNK_BYTES),
            Some(161)
        );
    }

    #[test]
    fn plan_chunks_rejects_a_bad_chunk_size() {
        assert_eq!(plan_chunks(0, DEFAULT_CHUNK_BYTES), Some(0));
        assert_eq!(plan_chunks(FULL_FRAME_BYTES, 0), None);
        assert_eq!(plan_chunks(FULL_FRAME_BYTES, 3), None);
        assert_eq!(plan_chunks(FULL_FRAME_BYTES, MAX_CHUNK_BYTES + 2), None);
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
        // 8 rows fit in one default chunk (one SPI write of that many words).
        let area_bytes = FRAME_STRIDE * 8;
        assert!(area_bytes <= DEFAULT_CHUNK_BYTES);
        assert_eq!(chunk_lens(&events), vec![area_bytes / 2]);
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
        assert_eq!(chunk_lens(&bus.events()), vec![3, 1]);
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
    fn other_bits_of_the_mode_register_are_kept() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0xFFFF]);
        let area = Area::new(0, 0, 4, 1).unwrap();
        driver(&bus)
            .load_area(0, area, &frame(), Endian::Big, Rotation::Rot0)
            .unwrap();
        assert!(bus.events().contains(&Event::Write(vec![0xFFFB])));
    }

    #[test]
    fn pack_row_mirrored_reverses_pixels() {
        let mut out = [0_u16; 2];
        pack_row_mirrored(&[0x12, 0x34, 0xAB, 0xCD], &mut out);
        assert_eq!(out, [0xABCD, 0x1234]);
        pack_row_mirrored(&[1, 2, 3], &mut out);
        assert_eq!(out, [0x0102, 0x1234]);
    }

    fn mirrored_pixels(word: u16) -> [u8; 4] {
        [0, 4, 8, 12].map(|shift| u8::try_from(word >> shift & 15).unwrap())
    }

    #[test]
    fn little_endian_reads_nibbles_from_the_low_end() {
        let mut out = [0_u16; 2];
        pack_row_mirrored(&[0x01, 0x23, 0x45, 0x67], &mut out);
        let screen: Vec<u8> = out.iter().flat_map(|w| mirrored_pixels(*w)).collect();
        assert_eq!(screen, vec![7, 6, 5, 4, 3, 2, 1, 0]);
    }

    #[test]
    fn golden_mirrored_load() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0, 0]);
        let src = frame();
        let area = Area::new(4, 1, 8, 1).unwrap();
        driver(&bus)
            .load_area_mirrored(0x0012_3456, area, &src)
            .unwrap();
        let s = FRAME_STRIDE + 2;
        let data = vec![
            u16::from_be_bytes([src[s + 2], src[s + 3]]),
            u16::from_be_bytes([src[s], src[s + 1]]),
        ];
        let events = bus.events();
        let start = events
            .iter()
            .position(|e| *e == Event::Cmd(0x0021))
            .unwrap();
        assert_eq!(
            events[start..],
            [
                Event::Cmd(0x0021),
                Event::Write(vec![0x0020]),
                Event::Write(vec![PANEL_WIDTH - 12]),
                Event::Write(vec![1]),
                Event::Write(vec![8]),
                Event::Write(vec![1]),
                Event::Write(data),
                Event::Cmd(0x0022),
            ]
        );
    }

    #[test]
    fn mirror_x_maps_the_edges() {
        let full = Area::new(0, 0, PANEL_WIDTH, 4).unwrap();
        assert_eq!(full.mirror_x(), full);
        let left = Area::new(0, 2, 8, 4).unwrap();
        assert_eq!(
            left.mirror_x(),
            Area::new(PANEL_WIDTH - 8, 2, 8, 4).unwrap()
        );
        assert_eq!(left.mirror_x().mirror_x(), left);
    }

    #[test]
    fn load_address_is_read_back() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0x003D, 0xBE78]);
        assert_eq!(driver(&bus).read_load_address().unwrap(), 0x003D_BE78);
        assert_eq!(
            bus.events(),
            vec![
                Event::Cmd(0x0010),
                Event::Write(vec![0x020A]),
                Event::Read(vec![0x003D]),
                Event::Cmd(0x0010),
                Event::Write(vec![0x0208]),
                Event::Read(vec![0xBE78]),
            ]
        );
    }

    #[test]
    fn memory_burst_read_golden() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0x1111, 0x2222]);
        let mut out = [0_u16; 2];
        driver(&bus).read_memory(0x003D_BE78, &mut out).unwrap();
        assert_eq!(out, [0x1111, 0x2222]);
        assert_eq!(
            bus.events(),
            vec![
                Event::Cmd(0x0012),
                Event::Write(vec![0xBE78]),
                Event::Write(vec![0x003D]),
                Event::Write(vec![2]),
                Event::Write(vec![0]),
                Event::Cmd(0x0013),
                Event::Read(vec![0x1111, 0x2222]),
                Event::Cmd(0x0015),
            ]
        );
    }

    #[test]
    fn probe_reads_four_words_of_row_zero() {
        let bus = RecordingBus::new();
        bus.script_reads(&[0xAAAA, 0xBBBB, 0xCCCC, 0xDDDD]);
        let src = frame();
        let area = Area::new(0, 0, PANEL_WIDTH, 2).unwrap();
        let probes = driver(&bus)
            .probe_mirrored_load(0x1000, area, &src)
            .unwrap();
        let pixels: Vec<u16> = probes.iter().map(|p| p.pixel).collect();
        assert_eq!(pixels, vec![0, 468, 936, 1870]);
        let got: Vec<u16> = probes.iter().map(|p| p.got).collect();
        assert_eq!(got, vec![0xAAAA, 0xBBBB, 0xCCCC, 0xDDDD]);
        let last = src[FRAME_STRIDE - 1];
        assert_eq!(
            probes[0].expected,
            u16::from(last & 0xF0) << 8 | u16::from(last << 4)
        );
        assert_eq!(
            probes[3].expected,
            u16::from(src[0] & 0xF0) | u16::from(src[0] << 4) << 8
        );
        let starts: Vec<Vec<Event>> = bus.events().chunks(8).map(<[Event]>::to_vec).collect();
        assert_eq!(starts[1][1], Event::Write(vec![0x1000 + 468]));
        assert_eq!(starts[0][7], Event::Cmd(CMD_MEM_BST_END));
    }

    #[test]
    fn probe_address_follows_the_mirrored_row() {
        let bus = RecordingBus::new();
        let area = Area::new(0, 3, 8, 1).unwrap();
        driver(&bus)
            .probe_mirrored_load(0x2000, area, &frame())
            .unwrap();
        let byte = 3 * u32::from(PANEL_WIDTH) + u32::from(PANEL_WIDTH) - 8;
        let low = u16::try_from((0x2000 + byte) & 0xFFFF).unwrap();
        assert_eq!(bus.events()[1], Event::Write(vec![low]));
    }

    #[test]
    fn memory_word_of_a_small_mirrored_area() {
        let mut src = vec![0_u8; FRAME_STRIDE];
        src[2..4].copy_from_slice(&[0x12, 0x34]);
        let area = Area::new(4, 0, 4, 1).unwrap();
        let x = PANEL_WIDTH - 8;
        assert_eq!(memory_word(&src, area, x), 0x3040);
        assert_eq!(memory_word(&src, area, x + 2), 0x1020);
        assert_eq!(memory_word(&[], area, x), 0);
    }

    #[test]
    fn probe_rejects_bad_input() {
        let bus = RecordingBus::new();
        let good = Area::new(0, 0, 4, 1).unwrap();
        let bad = Area { x: 1, ..good };
        let mut d = driver(&bus);
        assert_eq!(
            d.probe_mirrored_load(0, bad, &frame()),
            Err(Error::Area(crate::AreaError::Misaligned))
        );
        assert_eq!(d.probe_mirrored_load(0, good, &[]), Err(Error::BadSource));
        assert_eq!(probe_offsets(0), [0, 0, 0, 0]);
        assert_eq!(probe_offsets(4), [0, 0, 2, 2]);
    }

    #[test]
    fn full_load_pauses_after_every_chunk() {
        let bus = RecordingBus::new();
        let area = Area::new(0, 0, PANEL_WIDTH, 160).unwrap();
        let big = vec![0_u8; FRAME_STRIDE * 160];
        driver(&bus)
            .load_area(0, area, &big, Endian::Big, Rotation::Rot0)
            .unwrap();
        let chunks = (FRAME_STRIDE * 160).div_ceil(DEFAULT_CHUNK_BYTES) as u64;
        assert_eq!(bus.delayed_ns(), chunks * 1_000_000);
    }

    #[test]
    fn full_frame_load_uses_one_data_write_per_chunk() {
        let bus = RecordingBus::new();
        let area = Area::new(0, 0, PANEL_WIDTH, PANEL_HEIGHT).unwrap();
        let big = vec![0_u8; FRAME_STRIDE * usize::from(PANEL_HEIGHT)];
        driver(&bus)
            .load_area(0, area, &big, Endian::Big, Rotation::Rot0)
            .unwrap();
        let chunks = (FRAME_STRIDE * usize::from(PANEL_HEIGHT)).div_ceil(DEFAULT_CHUNK_BYTES);
        assert_eq!(bus.delayed_ns(), chunks as u64 * 1_000_000);
        assert!(bus.spi_writes() <= 2 * chunks + 60, "{}", bus.spi_writes());
    }

    #[test]
    fn tap_area_load_sends_full_chunks_without_a_pause() {
        let bus = RecordingBus::new();
        let area = Area::new(752, 132, 1120, 1272).unwrap();
        let src = vec![0x5A_u8; FULL_FRAME_BYTES];
        driver(&bus)
            .load_area_mirrored_esphome(0, area, &src)
            .unwrap();
        let bytes: usize = 1120 / 2 * 1272;
        let chunks = bytes.div_ceil(DEFAULT_CHUNK_BYTES);
        assert_eq!(chunks, 87);
        let lens = chunk_lens(&bus.events());
        assert_eq!(lens.len(), chunks);
        assert!(
            lens[..chunks - 1]
                .iter()
                .all(|n| *n == DEFAULT_CHUNK_BYTES / 2)
        );
        assert_eq!(lens.iter().sum::<usize>(), bytes / 2);
        assert_eq!(bus.delayed_ns(), 0);
        let small = RecordingBus::new();
        let one = Area::new(0, 0, 4, 1).unwrap();
        driver(&small)
            .load_area_mirrored_esphome(0, one, &src)
            .unwrap();
        assert_eq!(bus.spi_writes() - small.spi_writes(), 2 * (chunks - 1));
    }

    #[test]
    fn busy_lut_poll_before_a_load_pauses() {
        let bus = RecordingBus::new();
        bus.script_reads(&[5, 5, 0]);
        let area = Area::new(0, 0, 4, 1).unwrap();
        driver(&bus)
            .load_area(0, area, &frame(), Endian::Big, Rotation::Rot0)
            .unwrap();
        assert!(bus.delayed_ns() >= 2 * 1_000_000);
    }

    #[test]
    fn chunker_edge_cases() {
        let mut c = Chunker::new(4).unwrap();
        assert!(c.rest().is_none());
        assert!(c.push([1, 2]).is_none());
        assert_eq!(c.push([3, 4]), Some(&[1, 2, 3, 4][..]));
        assert!(c.push([5, 6]).is_none());
        assert_eq!(c.rest(), Some(&[5, 6][..]));
        c.fill = c.bytes.len();
        assert!(c.push([9, 9]).is_none());
    }
}
