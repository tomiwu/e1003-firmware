//! The payment QR card (07c) with a QR from the server contract (`payments.qr`: `size` and hex
//! `bits`). The PNG of the card is decoded with a QR reader to prove that a phone can scan it.
//! All data is invented.

use std::fmt::Write;

use e1003_core::contract::{Data, parse};
use e1003_core::framebuffer::FrameBuffer;
use e1003_core::layout::{RIGHT_X, Rect};
use e1003_core::payment_list as pl;
use e1003_core::qr::{QrMatrix, encode_payload};
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::app::{App, Overlay};
use crate::gate1::{FIRST_ROW, SLOT_CARD, after};
use crate::{assert_snapshot, render_png};

/// The text that the invented server QR (fixture `payment-server-qr`) encodes.
const TRANSFER_TEXT: &str = "|PL|TEST-ONLY-ACCOUNT|002800|TEST RECIPIENT NAME|TEST TITLE OF A MADE-UP PAYMENT FOR QR (test)|||";

fn decode_png(png: &[u8]) -> Vec<String> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .unwrap()
        .to_luma8();
    let (w, h) = (img.width(), img.height());
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(
        usize::try_from(w).unwrap(),
        usize::try_from(h).unwrap(),
        |x, y| {
            let (x, y) = (u32::try_from(x).unwrap(), u32::try_from(y).unwrap());
            img.get_pixel(x, y).0[0]
        },
    );
    prepared
        .detect_grids()
        .iter()
        .map(|g| g.decode().unwrap().1)
        .collect()
}

fn card_of(app: App) -> App {
    let shown = after(app, &[SLOT_CARD, FIRST_ROW]);
    assert_eq!(shown.overlay, Overlay::Card { index: 0 });
    shown
}

/// The fixture body with `bits` filled as the server does: `size * size` modules, no row
/// padding, hex. The text is a version 5 code (37 modules), like the server mock.
fn fixture_body() -> String {
    let path = format!(
        "{}/fixtures/payment-server-qr.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let body = std::fs::read_to_string(path).unwrap();
    let qr = encode_payload(TRANSFER_TEXT).unwrap();
    assert_eq!(qr.size(), 37);
    body.replace("@BITS@", &server_bits(&qr))
}

fn server_bits(qr: &QrMatrix) -> String {
    let side = usize::from(qr.size());
    let mut bytes = vec![0u8; (side * side).div_ceil(8)];
    for i in 0..side * side {
        if qr.module(
            u8::try_from(i % side).unwrap(),
            u8::try_from(i / side).unwrap(),
        ) {
            bytes[i / 8] |= 0x80 >> (i % 8);
        }
    }
    bytes.iter().fold(String::new(), |mut hex, b| {
        write!(hex, "{b:02x}").unwrap();
        hex
    })
}

fn app_from_body(body: &str) -> App {
    let data: Data = parse(body.as_bytes()).unwrap();
    App::new(data, crate::gate1::TODAY, crate::gate1::NOW)
}

#[test]
fn the_card_png_from_the_server_qr_scans_to_the_transfer_text() {
    let shown = card_of(app_from_body(&fixture_body()));
    let fb = shown.scene().render();
    assert_snapshot("v6_07c_payment_server_qr", &fb);
    // The panel shows the code twice: the small card on the left and the 07c card on the right.
    assert_eq!(decode_png(&render_png(&fb)), [TRANSFER_TEXT, TRANSFER_TEXT]);
}

#[test]
fn the_home_slot_card_from_the_server_qr_scans_to_the_transfer_text() {
    let home = app_from_body(&fixture_body());
    let png = render_png(&home.scene().render());
    assert_eq!(decode_png(&png), [TRANSFER_TEXT]);
}

#[test]
fn a_server_qr_that_is_not_valid_gives_the_fallback_and_no_code() {
    let good = fixture_body();
    let cut = good.replace("\"size\": 37", "\"size\": 36");
    assert_ne!(cut, good, "the fixture has the size field");
    let shown = card_of(app_from_body(&cut));
    let fb = shown.scene().render();
    assert_snapshot("v6_07c_payment_qr_fallback", &fb);
    let png = render_png(&fb);
    assert!(decode_png(&png).is_empty(), "no code on the panel");
    assert_eq!(black_in(&fb, card_qr_box()), 0);
}

#[test]
fn a_missing_server_qr_gives_the_fallback_and_no_code() {
    let good = fixture_body();
    let start = good.find(",\n  \"qr\"").expect("qr block");
    let end = good[start..].find("}\n").expect("end of the qr block") + start;
    let without = format!("{}{}", &good[..start], &good[end + 1..]);
    assert!(!without.contains("\"bits\""));
    let shown = card_of(app_from_body(&without));
    let png = render_png(&shown.scene().render());
    assert_eq!(decode_png(&png).len(), 0, "no code on the panel");
}

fn card_qr_box() -> Rect {
    Rect::new(RIGHT_X, 114 + pl::HEADER_H + 40, 540, 540)
}

fn black_in<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &FrameBuffer<B>, area: Rect) -> usize {
    let mut n = 0;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let at = (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
            n += usize::from(fb.pixel(at.0, at.1) == Some(Gray4::BLACK));
        }
    }
    n
}
