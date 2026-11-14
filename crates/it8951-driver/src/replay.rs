//! Replay test of the working reference sequence (issue 90).
//!
//! The reference is the SPI sequence of the `ESPHome` driver that works on this board (the table
//! in issue 90). The test builds the reference line log from that table, runs our real path on
//! the recording mock and compares the two logs frame by frame. A known difference is in
//! [`ALLOWED`], with a reason.
extern crate std;

use std::format;
use std::string::String;
use std::vec;
use std::vec::Vec;

use crate::display::{CMD_DPY_AREA, Mode};
use crate::driver::{DEV_INFO_WORDS, It8951};
use crate::image::{CMD_LD_IMG_END, CMD_MEM_BST_END, FRAME_STRIDE, memory_word};
use crate::testing::{BusCs, BusDelay, BusHrdy, BusSpi, Event, MockError, RecordingBus, Wire};
use crate::transport::{BULK_WORDS, Transport};
use crate::vcom::BOARD_VCOM_MV;
use crate::{Area, PANEL_HEIGHT, PANEL_WIDTH};

/// A known difference between our driver and the reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Allowed {
    /// Our init sends `SYS_RUN` before `GET_DEV_INFO`. The reference sends it only in a retry.
    /// `SYS_RUN` only wakes the controller. It does not change the panel.
    SysRunFirst,
    /// ADR 0002: we do not write VCOM at each boot. We read VCOM once, after the forced
    /// temperature. The reference writes 1400 mV and reads it back before `I80CPCR`.
    VcomReadOnlyAfterInit,
    /// Our one-word read also waits for HRDY before the dummy word. A wait for a high HRDY
    /// sends nothing on the bus.
    WaitBeforeDummy,
    /// We send the pixels in frames of [`BULK_WORDS`] words, each with its own preamble, so
    /// that the firmware can yield between the frames. The reference sends one frame.
    ChunkedPixelFrames,
    /// Issue 268: we read `UP1SR+2` two times at the cold start and keep the value with bit 2
    /// clear. The load writes the kept value and reads nothing. The reference reads `UP1SR+2`
    /// before each load and writes it back with bit 2 clear. A stale reply of that read put a
    /// wrong value into the register on the device.
    Up1srKeptValue,
}

const ALLOWED: [Allowed; 5] = [
    Allowed::SysRunFirst,
    Allowed::VcomReadOnlyAfterInit,
    Allowed::WaitBeforeDummy,
    Allowed::ChunkedPixelFrames,
    Allowed::Up1srKeptValue,
];

const IMG_ADDR: u32 = 0x003D_BE78;
/// `UP1SR+2` of the device (`0x0020`) with the 1bpp bit set, so that the clear changes it.
const UP1SR_BEFORE: u16 = 0x0024;

/// 16 vertical grey bars, black on the left, white on the right (4bpp, two pixels a byte).
fn grey_bars() -> Vec<u8> {
    let row: Vec<u8> = (0..FRAME_STRIDE)
        .map(|byte| {
            let bar = u8::try_from(byte * 2 * 16 / usize::from(PANEL_WIDTH)).unwrap();
            bar << 4 | bar
        })
        .collect();
    row.repeat(usize::from(PANEL_HEIGHT))
}

fn dev_info_words() -> [u16; DEV_INFO_WORDS] {
    let mut words = [0_u16; DEV_INFO_WORDS];
    words[..4].copy_from_slice(&[PANEL_WIDTH, PANEL_HEIGHT, 0xBE78, 0x003D]);
    words
}

/// The pixel words of the reference: per row the words in reverse order, the wire bytes of a
/// word are the frame bytes `2k` and `2k + 1`.
fn reference_pixels(src: &[u8]) -> Vec<u16> {
    src.chunks(FRAME_STRIDE)
        .flat_map(|row| {
            (0..FRAME_STRIDE / 2)
                .rev()
                .map(|k| u16::from_be_bytes([row[2 * k], row[2 * k + 1]]))
        })
        .collect()
}

/// Builds the line log of the reference driver.
struct Reference {
    wire: Vec<Wire>,
    allow: Vec<Allowed>,
}

impl Reference {
    fn allows(&self, item: Allowed) -> bool {
        self.allow.contains(&item)
    }

    fn frame(&mut self, preamble: u16, body: &[Wire]) {
        self.wire
            .extend([Wire::CsLow, Wire::Hrdy, Wire::Out(preamble)]);
        self.wire.extend_from_slice(body);
        self.wire.push(Wire::CsHigh);
    }

    fn cmd(&mut self, cmd: u16) {
        self.frame(0x6000, &[Wire::Hrdy, Wire::Out(cmd)]);
    }

    fn write(&mut self, words: &[u16]) {
        for word in words {
            self.frame(0x0000, &[Wire::Hrdy, Wire::Out(*word)]);
        }
    }

    fn read1(&mut self, value: u16) {
        let mut body = Vec::new();
        if self.allows(Allowed::WaitBeforeDummy) {
            body.push(Wire::Hrdy);
        }
        body.extend([Wire::In(0), Wire::Hrdy, Wire::In(value)]);
        self.frame(0x1000, &body);
    }

    fn read_n(&mut self, values: &[u16]) {
        let mut body = vec![Wire::Hrdy, Wire::In(0), Wire::Hrdy];
        body.extend(values.iter().map(|v| Wire::In(*v)));
        self.frame(0x1000, &body);
    }

    fn reg_rd(&mut self, addr: u16, value: u16) {
        self.cmd(0x0010);
        self.write(&[addr]);
        self.read1(value);
    }

    fn reg_wr(&mut self, addr: u16, value: u16) {
        self.cmd(0x0011);
        self.write(&[addr, value]);
    }

    fn vcom_read(&mut self) {
        self.cmd(0x0039);
        self.write(&[0x0000]);
        self.read1(BOARD_VCOM_MV);
    }

    fn pixels(&mut self, words: &[u16]) {
        let size = if self.allows(Allowed::ChunkedPixelFrames) {
            BULK_WORDS
        } else {
            words.len()
        };
        for part in words.chunks(size) {
            let mut body = vec![Wire::Hrdy];
            body.extend(part.iter().map(|w| Wire::Out(*w)));
            self.frame(0x0000, &body);
        }
    }
}

/// The reference sequence: wait HRDY after the reset, init, one full-area mirrored 4bpp load
/// of `src` and `DPY_AREA` GC16.
fn reference(allow: &[Allowed], src: &[u8]) -> Vec<Wire> {
    let mut r = Reference {
        wire: vec![Wire::Hrdy],
        allow: allow.to_vec(),
    };
    if r.allows(Allowed::SysRunFirst) {
        r.cmd(0x0001);
    }
    r.cmd(0x0302);
    r.read_n(&dev_info_words());
    if !r.allows(Allowed::VcomReadOnlyAfterInit) {
        r.cmd(0x0039);
        r.write(&[0x0002, BOARD_VCOM_MV]);
        r.vcom_read();
    }
    r.reg_wr(0x0004, 0x0001);
    r.cmd(0x0040);
    r.write(&[0x0001, 14]);
    if r.allows(Allowed::VcomReadOnlyAfterInit) {
        r.vcom_read();
    }
    let kept = r.allows(Allowed::Up1srKeptValue);
    if kept {
        r.reg_rd(0x113A, UP1SR_BEFORE);
        r.reg_rd(0x113A, UP1SR_BEFORE);
    }
    r.reg_rd(0x1224, 0);
    r.reg_wr(0x020A, 0x003D);
    r.reg_wr(0x0208, 0xBE78);
    if !kept {
        r.reg_rd(0x113A, UP1SR_BEFORE);
    }
    r.reg_wr(0x113A, UP1SR_BEFORE & !0x0004);
    r.cmd(0x0021);
    r.write(&[0x0020, 0, 0, PANEL_WIDTH, PANEL_HEIGHT]);
    r.pixels(&reference_pixels(src));
    r.cmd(0x0022);
    r.cmd(0x0034);
    r.write(&[0, 0, PANEL_WIDTH, PANEL_HEIGHT, 2]);
    r.wire
}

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

/// A reset pin that does nothing.
struct Rst;

impl embedded_hal::digital::ErrorType for Rst {
    type Error = MockError;
}

impl embedded_hal::digital::OutputPin for Rst {
    fn set_low(&mut self) -> Result<(), MockError> {
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), MockError> {
        Ok(())
    }
}

/// Runs our real path (the path of the firmware refresh) and returns the bus.
fn run_ours(src: &[u8]) -> RecordingBus {
    let bus = RecordingBus::new();
    let mut reads = dev_info_words().to_vec();
    reads.extend([BOARD_VCOM_MV, UP1SR_BEFORE, UP1SR_BEFORE, 0]);
    bus.script_reads(&reads);
    let mut d = driver(&bus);
    d.reset(&mut Rst, &mut bus.delay()).unwrap();
    let info = d.init().unwrap();
    assert_eq!(info.img_buf_addr, IMG_ADDR);
    assert_eq!(
        d.vcom_ensure(BOARD_VCOM_MV).unwrap(),
        (BOARD_VCOM_MV, false)
    );
    assert!(!d.up1sr_cold_read().unwrap().fallback());
    let area = Area::new(0, 0, PANEL_WIDTH, PANEL_HEIGHT).unwrap();
    d.update_mirrored(info.img_buf_addr, area, src, Mode::GC16)
        .unwrap();
    bus
}

/// Splits a line log into groups. Each group ends with a CS high edge.
fn frames(wire: &[Wire]) -> Vec<&[Wire]> {
    wire.split_inclusive(|w| *w == Wire::CsHigh).collect()
}

fn short(frame: &[Wire]) -> String {
    let head: Vec<String> = frame.iter().take(8).map(|w| format!("{w:?}")).collect();
    format!("[{} .. {} items]", head.join(" "), frame.len())
}

/// The first frame that is different, as text. `None` when the logs are equal.
fn first_difference(ours: &[Wire], reference: &[Wire]) -> Option<String> {
    let (a, b) = (frames(ours), frames(reference));
    let at = (0..a.len().max(b.len())).find(|i| a.get(*i) != b.get(*i))?;
    let text = |f: Option<&&[Wire]>| f.map_or_else(|| String::from("none"), |f| short(f));
    Some(format!(
        "frame {at}: ours {} reference {}",
        text(a.get(at)),
        text(b.get(at))
    ))
}

#[test]
fn our_frames_replay_the_reference_word_for_word() {
    let src = grey_bars();
    let ours = run_ours(&src).wire();
    let diff = first_difference(&ours, &reference(&ALLOWED, &src));
    assert_eq!(diff, None);
}

#[test]
fn every_allowed_difference_is_necessary() {
    let src = grey_bars();
    let ours = run_ours(&src).wire();
    for item in ALLOWED {
        let fewer: Vec<Allowed> = ALLOWED.into_iter().filter(|a| *a != item).collect();
        assert!(
            first_difference(&ours, &reference(&fewer, &src)).is_some(),
            "{item:?} is not necessary"
        );
    }
}

#[test]
fn no_memory_burst_between_load_end_and_display() {
    let events = run_ours(&grey_bars()).events();
    let end = events
        .iter()
        .position(|e| *e == Event::Cmd(CMD_LD_IMG_END))
        .unwrap();
    assert_eq!(events[end + 1], Event::Cmd(CMD_DPY_AREA));
    assert_eq!(CMD_MEM_BST_END, 0x0015);
}

#[test]
fn memory_model_gives_the_device_readback() {
    let src = grey_bars();
    let area = Area::new(0, 0, PANEL_WIDTH, PANEL_HEIGHT).unwrap();
    let words: Vec<u16> = [0, 234, 468, 934]
        .into_iter()
        .map(|x| memory_word(&src, area, x))
        .collect();
    assert_eq!(words, vec![0xF0F0, 0xD0D0, 0xB0B0, 0x8080]);
}
