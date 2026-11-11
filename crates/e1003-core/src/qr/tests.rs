//! Tests of the QR bit matrix. The payload is invented test data.

use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use qrcodegen::{Mask, QrCode, QrCodeEcc as EccHeap, QrSegment, Version as HeapVersion};
use qrcodegen_no_heap::{QrCode as QrCodeHeapless, QrCodeEcc, Version};

use super::*;
use crate::framebuffer::FrameBuffer;

pub(crate) const PAYLOAD: &str = "TEST-ONLY 0000";

fn alphabet(i: u32) -> char {
    match i {
        0..=25 => char::from(b'A' + u8::try_from(i).unwrap()),
        26..=51 => char::from(b'a' + u8::try_from(i - 26).unwrap()),
        52..=61 => char::from(b'0' + u8::try_from(i - 52).unwrap()),
        62 => '+',
        _ => '/',
    }
}

fn encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(alphabet((n >> (18 - 6 * k)) & 63));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Rows of the invented code, packed like the server contract does.
pub(crate) fn rows(payload: &str) -> (u32, Vec<String>) {
    let mut temp = [0u8; Version::MAX.buffer_len()];
    let mut out = [0u8; Version::MAX.buffer_len()];
    let code = QrCodeHeapless::encode_text(
        payload,
        &mut temp,
        &mut out,
        QrCodeEcc::Medium,
        Version::MIN,
        Version::MAX,
        None,
        true,
    )
    .unwrap();
    let n = code.size();
    let rows = (0..n)
        .map(|y| {
            let mut bytes = alloc::vec![0u8; usize::try_from((n + 7) / 8).unwrap()];
            for x in 0..n {
                if code.get_module(x, y) {
                    bytes[usize::try_from(x / 8).unwrap()] |= 0x80 >> (x % 8);
                }
            }
            encode(&bytes)
        })
        .collect();
    (u32::try_from(n).unwrap(), rows)
}

pub(crate) fn matrix() -> QrMatrix {
    let (size, rows) = rows(PAYLOAD);
    QrMatrix::parse(size, &rows).unwrap()
}

#[test]
fn parse_reads_every_module() {
    let (size, rows) = rows(PAYLOAD);
    let m = QrMatrix::parse(size, &rows).unwrap();
    assert_eq!(u32::from(m.size()), size);
    assert!(m.module(0, 0));
    assert!(!m.module(7, 0));
    assert!(!m.module(m.size(), 0));
    assert!(!m.module(0, m.size()));
}

#[test]
fn bad_matrices_give_typed_errors() {
    let (size, good) = rows(PAYLOAD);
    let short: Vec<String> = good.iter().take(3).cloned().collect();
    let mut long_row = good.clone();
    long_row[2] = alloc::format!("{}AAAA", long_row[2]);
    let mut bad_char = good.clone();
    bad_char[1] = "!!!!!!!!".into();
    let mut bad_pad = good.clone();
    bad_pad[0] = "A".into();
    assert_eq!(QrMatrix::parse(20, &good), Err(QrError::Size(20)));
    assert_eq!(QrMatrix::parse(178, &good), Err(QrError::Size(178)));
    assert_eq!(QrMatrix::parse(22, &good), Err(QrError::Size(22)));
    assert_eq!(QrMatrix::parse(size, &short), Err(QrError::RowCount));
    assert_eq!(QrMatrix::parse(size, &long_row), Err(QrError::RowLength(2)));
    assert_eq!(QrMatrix::parse(size, &bad_char), Err(QrError::Base64(1)));
    assert_eq!(QrMatrix::parse(size, &bad_pad), Err(QrError::Base64(0)));
}

#[test]
fn module_size_fits_the_box() {
    assert_eq!(module_px(37, 360), 8);
    assert_eq!(module_px(37, 540), 12);
    assert_eq!(module_px(21, 360), 12);
    assert_eq!(module_px(177, 360), 1);
    assert_eq!(module_px(177, 540), 2);
    for n in (21..=177u8).step_by(4) {
        let m = module_px(n, 360);
        assert!(
            u32::from(m) * u32::from(n) <= 360,
            "data modules for size {n}"
        );
        assert!(drawn_side(n, 360) <= 360);
    }
}

#[test]
fn module_size_fills_the_520_box_for_version_one() {
    const BOX: u16 = 520;
    assert_eq!(module_px(21, BOX), 18);
    assert_eq!(drawn_side(21, BOX), BOX);
    assert!(u32::from(drawn_side(21, BOX)) * 100 >= u32::from(BOX) * FILL_MIN_PERCENT);
}

pub(crate) fn decode(
    fb: &FrameBuffer<alloc::boxed::Box<[u8]>>,
    x0: u16,
    y0: u16,
    side: u16,
) -> Vec<String> {
    let side = usize::from(side);
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
        let level = fb
            .pixel(
                x0 + u16::try_from(x).unwrap(),
                y0 + u16::try_from(y).unwrap(),
            )
            .unwrap();
        level.luma() * 17
    });
    img.detect_grids()
        .iter()
        .map(|g| g.decode().unwrap().1)
        .collect()
}

#[test]
fn rendered_code_reads_back_the_payload() {
    let m = matrix();
    for box_px in [360u16, 540] {
        let mut fb = FrameBuffer::new_boxed();
        let _ = embedded_graphics_core::draw_target::DrawTarget::clear(&mut fb, Gray4::new(9));
        draw_qr(&mut fb, &m, 100, 50, box_px);
        assert_eq!(decode(&fb, 100, 50, box_px), [PAYLOAD], "box {box_px}");
        assert_eq!(fb.pixel(99, 50), Some(Gray4::new(9)), "left of the box");
        assert_eq!(fb.pixel(100, 50), Some(Gray4::WHITE), "quiet zone");
    }
}

#[test]
fn device_encode_matches_golden_reference() {
    const LONG: &str = "INVENTED ASCII PAYLOAD FOR VERSION-TWENTY QR ENCODE TEST 0000";
    for payload in [PAYLOAD, LONG] {
        let device = super::encode_payload(payload).expect("fits in version 20");
        let segs = QrSegment::make_segments(payload);
        let golden = QrCode::encode_segments_advanced(
            &segs,
            EccHeap::Low,
            HeapVersion::new(1),
            HeapVersion::new(20),
            None::<Mask>,
            false,
        )
        .expect("fits in version 20");
        assert_eq!(
            usize::from(device.size()),
            usize::try_from(golden.size()).unwrap_or(usize::MAX),
            "size for {payload}"
        );
        for y in 0..device.size() {
            for x in 0..device.size() {
                assert_eq!(
                    device.module(x, y),
                    golden.get_module(i32::from(x), i32::from(y)),
                    "module ({x},{y}) for {payload}"
                );
            }
        }
    }
}

#[test]
fn fingerprint_tells_codes_apart() {
    let a = matrix();
    let (size, rows) = rows("TEST-ONLY 0001");
    let b = QrMatrix::parse(size, &rows).unwrap();
    assert_eq!(a.fingerprint(), matrix().fingerprint());
    assert_ne!(a.fingerprint(), b.fingerprint());
}
