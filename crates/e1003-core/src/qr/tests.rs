use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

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
fn module_size_keeps_the_quiet_zone_in_the_520_box_for_version_one() {
    const BOX: u16 = 520;
    // 18 px modules would need 29 * 18 = 522 px and clip the quiet zone.
    assert_eq!(module_px(21, BOX), 17);
    assert_eq!(drawn_side(21, BOX), 29 * 17);
    assert!(BOX - drawn_side(21, BOX) < 29);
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

/// The server packing: `size * size` modules with no row padding, hex.
pub(crate) fn hex_bits(payload: &str) -> (u32, String) {
    let m = encode_payload(payload).unwrap();
    let n = usize::from(m.size());
    let mut bytes = alloc::vec![0u8; (n * n).div_ceil(8)];
    for i in 0..n * n {
        let (x, y) = (u8::try_from(i % n).unwrap(), u8::try_from(i / n).unwrap());
        if m.module(x, y) {
            bytes[i / 8] |= 0x80 >> (i % 8);
        }
    }
    let mut hex = String::new();
    for b in bytes {
        write!(hex, "{b:02x}").unwrap();
    }
    (u32::from(m.size()), hex)
}

#[test]
fn hex_bits_read_every_module_like_the_encoder() {
    for payload in [
        PAYLOAD,
        "|PL|TEST-ONLY-ACCOUNT|002800|TEST RECIPIENT|TEST TITLE (test)|||",
    ] {
        let (size, hex) = hex_bits(payload);
        let parsed = QrMatrix::from_hex_bits(size, &hex).unwrap();
        assert_eq!(parsed, encode_payload(payload).unwrap(), "{payload}");
        let upper = QrMatrix::from_hex_bits(size, &hex.to_uppercase()).unwrap();
        assert_eq!(upper, parsed, "upper case hex");
    }
}

#[test]
fn bad_hex_bits_give_typed_errors() {
    let (size, hex) = hex_bits(PAYLOAD);
    let half = hex.len() / 2;
    assert_eq!(QrMatrix::from_hex_bits(20, &hex), Err(BitsError::Size(20)));
    assert_eq!(QrMatrix::from_hex_bits(size, "abc"), Err(BitsError::Hex));
    assert_eq!(
        QrMatrix::from_hex_bits(size, &hex.replace('f', "g")),
        Err(BitsError::Hex)
    );
    assert_eq!(
        QrMatrix::from_hex_bits(size, &hex[..half]),
        Err(BitsError::Length(half / 2))
    );
    let long = alloc::format!("{hex}00");
    assert_eq!(
        QrMatrix::from_hex_bits(size, &long),
        Err(BitsError::Length(hex.len() / 2 + 1))
    );
    assert_eq!(QrMatrix::from_hex_bits(size, ""), Err(BitsError::Length(0)));
}

#[test]
fn bits_errors_have_a_message() {
    use alloc::string::ToString;
    assert_eq!(BitsError::Size(20).to_string(), "QR size 20 is not valid");
    assert_eq!(BitsError::Hex.to_string(), "QR bits are not hex");
    assert_eq!(
        BitsError::Length(3).to_string(),
        "QR bits have 3 bytes, which is wrong"
    );
}

/// Pixels of white between the edge of the box and the first data module, on one side.
fn quiet_px_in_box(n: u8, box_px: u16) -> u32 {
    let m = u32::from(module_px(n, box_px));
    (u32::from(box_px) - u32::from(n) * m) / 2
}

#[test]
fn every_size_keeps_four_quiet_modules_inside_the_box() {
    for box_px in [313u16, 360, 520, 540] {
        for n in (21..=177u8).step_by(4) {
            let m = u32::from(module_px(n, box_px));
            assert!(m >= 1, "size {n}, box {box_px}");
            assert!(
                drawn_side(n, box_px) <= box_px,
                "code and quiet zone fit: size {n}, box {box_px}"
            );
            assert!(
                quiet_px_in_box(n, box_px) >= 4 * m,
                "quiet zone: size {n}, box {box_px}"
            );
        }
    }
}

#[test]
fn the_earlier_clipped_cases_keep_four_quiet_modules() {
    // Before the fix: 360 px box, 25 modules, 11 px modules, 42 px quiet (needs 44).
    assert_eq!(module_px(25, 360), 10);
    assert!(quiet_px_in_box(25, 360) >= 4 * u32::from(module_px(25, 360)));
    // Before the fix: 520 px box, 21 modules, 18 px modules, 71 px quiet (needs 72).
    assert_eq!(module_px(21, 520), 17);
    assert!(quiet_px_in_box(21, 520) >= 4 * u32::from(module_px(21, 520)));
}

#[test]
fn drawn_modules_are_pure_black_on_pure_white_without_dithering() {
    let m = matrix();
    let mut fb = FrameBuffer::new_boxed();
    let _ = embedded_graphics_core::draw_target::DrawTarget::clear(&mut fb, Gray4::new(9));
    draw_qr(&mut fb, &m, 100, 50, 540);
    for y in 50..590u16 {
        for x in 100..640u16 {
            let level = fb.pixel(x, y).unwrap();
            assert!(level == Gray4::BLACK || level == Gray4::WHITE, "({x},{y})");
        }
    }
}
