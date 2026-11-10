//! Golden test of the whole bring-up path with the recording mock (issue 90).
extern crate std;

use std::vec;
use std::vec::Vec;

use crate::display::Mode;
use crate::driver::{DEV_INFO_WORDS, It8951, RESET_LOW_MS, RESET_SETTLE_MS};
use crate::image::FRAME_STRIDE;
use crate::testing::{Event, RecordingBus};
use crate::transport::Transport;
use crate::vcom::BOARD_VCOM_MV;
use crate::{Area, PANEL_HEIGHT, PANEL_WIDTH};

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

fn driver(
    bus: &RecordingBus,
) -> It8951<
    crate::testing::BusSpi<'_>,
    crate::testing::BusCs<'_>,
    crate::testing::BusHrdy<'_>,
    crate::testing::BusDelay<'_>,
> {
    It8951::new(Transport::new(
        bus.spi(),
        bus.cs(),
        bus.hrdy(),
        bus.delay(),
        5,
    ))
}

fn cmd_arg(cmd: u16, args: &[u16]) -> Vec<Event> {
    let mut events = vec![Event::Cmd(cmd)];
    events.extend(args.iter().map(|a| Event::Write(vec![*a])));
    events
}

fn lut_poll(value: u16) -> Vec<Event> {
    [cmd_arg(0x0010, &[0x1224]), vec![Event::Read(vec![value])]].concat()
}

#[test]
fn init_load_display_sleep_golden() {
    let bus = RecordingBus::new();
    let mut reads = dev_info_words().to_vec();
    reads.extend([1400, 0x0004, 0, 0x003D, 0xBE78]);
    reads.extend([0, 0, 3, 3, 0, 0]);
    bus.script_reads(&reads);
    let mut d = driver(&bus);
    let info = d.init().unwrap();
    assert_eq!(d.vcom_ensure(BOARD_VCOM_MV).unwrap(), (1400, false));
    let src = grey_bars();
    let area = Area::new(0, 0, PANEL_WIDTH, PANEL_HEIGHT).unwrap();
    d.load_area_mirrored(info.img_buf_addr, area, &src).unwrap();
    assert_eq!(d.read_load_address().unwrap(), 0x003D_BE78);
    d.display_area(area.mirror_x(), Mode::GC16).unwrap();
    d.wait_display_done().unwrap();
    d.finish().unwrap();

    let events = bus.events();
    let load = events
        .iter()
        .position(|e| *e == Event::Cmd(0x0021))
        .unwrap();
    let end = events
        .iter()
        .position(|e| *e == Event::Cmd(0x0022))
        .unwrap();
    let data: Vec<u16> = events[load + 6..end]
        .iter()
        .flat_map(|e| match e {
            Event::Write(w) => w.clone(),
            _ => vec![],
        })
        .collect();
    let row_words = FRAME_STRIDE / 2;
    assert_eq!(data.len(), row_words * usize::from(PANEL_HEIGHT));
    assert_eq!(data[0], 0xFFFF);
    assert_eq!(data[row_words - 1], 0x0000);
    assert_eq!(data[row_words * 1403], 0xFFFF);
    assert_eq!(data[row_words * 1404 - 1], 0x0000);

    let expected_head: Vec<Event> = [
        cmd_arg(0x0001, &[]),
        cmd_arg(0x0302, &[]),
        vec![Event::Read(dev_info_words().to_vec())],
        cmd_arg(0x0011, &[0x0004, 1]),
        cmd_arg(0x0040, &[1, 14]),
        cmd_arg(0x0039, &[0]),
        vec![Event::Read(vec![1400])],
        cmd_arg(0x0010, &[0x113A]),
        vec![Event::Read(vec![0x0004])],
        cmd_arg(0x0011, &[0x113A, 0]),
        lut_poll(0),
        cmd_arg(0x0011, &[0x020A, 0x003D]),
        cmd_arg(0x0011, &[0x0208, 0xBE78]),
        cmd_arg(0x0021, &[0x0120 & !0x0100, 0, 0, PANEL_WIDTH, PANEL_HEIGHT]),
    ]
    .concat();
    assert_eq!(events[..load + 6], expected_head[..]);
    let expected_tail: Vec<Event> = [
        vec![Event::Cmd(0x0022)],
        cmd_arg(0x0010, &[0x020A]),
        vec![Event::Read(vec![0x003D])],
        cmd_arg(0x0010, &[0x0208]),
        vec![Event::Read(vec![0xBE78])],
        cmd_arg(0x0034, &[0, 0, PANEL_WIDTH, PANEL_HEIGHT, 2]),
        lut_poll(0),
        lut_poll(0),
        lut_poll(3),
        lut_poll(3),
        lut_poll(0),
        lut_poll(0),
        vec![Event::Cmd(0x0003)],
    ]
    .concat();
    assert_eq!(events[end..], expected_tail[..]);
}

#[test]
fn reset_waits_for_the_controller_data() {
    let bus = RecordingBus::new();
    let mut rst = Rst::default();
    let mut delay = bus.delay();
    driver(&bus).reset(&mut rst, &mut delay).unwrap();
    assert_eq!(rst.0, vec![false, true]);
    const { assert!(RESET_LOW_MS >= 10 && RESET_SETTLE_MS >= 1500) };
    let ms = bus.delayed_ns() / 1_000_000;
    assert_eq!(ms, u64::from(RESET_LOW_MS + RESET_SETTLE_MS));
}

#[derive(Default)]
struct Rst(Vec<bool>);

impl embedded_hal::digital::ErrorType for Rst {
    type Error = crate::testing::MockError;
}

impl embedded_hal::digital::OutputPin for Rst {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        self.0.push(false);
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Self::Error> {
        self.0.push(true);
        Ok(())
    }
}

#[test]
fn load_sends_one_spi_write_for_each_chunk() {
    let bus = RecordingBus::new();
    let src = grey_bars();
    let area = Area::new(0, 0, PANEL_WIDTH, 8).unwrap();
    driver(&bus).load_area_mirrored(0, area, &src).unwrap();
    let words = FRAME_STRIDE / 2 * 8;
    assert_eq!(words, 3744);
    assert!(bus.spi_writes() < 100, "{} SPI writes", bus.spi_writes());
}

#[test]
fn engine_that_stays_idle_is_an_error_without_sleep() {
    let bus = RecordingBus::new();
    let mut d = driver(&bus);
    let area = Area::new(0, 0, 8, 2).unwrap();
    d.display_area(area, Mode::GC16).unwrap();
    assert_eq!(
        d.wait_display_done(),
        Err(crate::driver::Error::NoWaveform { waited_ms: 100 })
    );
    assert!(!bus.events().contains(&Event::Cmd(0x0003)));
}
