//! Tests of the TEST tag. Invented data only.

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::*;
use crate::framebuffer::FrameBuffer;

fn count(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, r: Rect, colour: Gray4) -> usize {
    let mut n = 0;
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let px = fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
            n += usize::from(px == Some(colour));
        }
    }
    n
}

#[test]
fn tag_is_at_least_40_px_high_and_holds_the_whole_label() {
    let r = tag_at(100, 200);
    assert!(r.h >= 40);
    assert!(i32::try_from(text::measure(FONT, LABEL)).unwrap() < r.w);
    assert!(text::ascent(FONT) + text::descent(FONT) <= r.h);
    assert!(LABEL.chars().all(|c| text::has_glyph(FONT, c)));
}

#[test]
fn tag_to_right_ends_at_right() {
    let r = tag_to_right(900, 200);
    assert_eq!(r.x + r.w, 900);
    assert_eq!(r.w, tag_at(0, 0).w);
    assert_eq!(r.y + r.h / 2, 200);
}

#[test]
fn draw_paints_white_text_on_black_only_for_test_data() {
    let mut fb = FrameBuffer::new_boxed();
    let r = tag_at(100, 200);
    assert_eq!(draw(&mut fb, r, false), None);
    assert_eq!(
        count(&fb, r, Gray4::WHITE),
        usize::try_from(r.w * r.h).unwrap()
    );
    assert_eq!(draw(&mut fb, r, true), Some(r));
    let black = count(&fb, r, Gray4::BLACK);
    let white = count(&fb, r, Gray4::WHITE);
    assert!(black > white, "inverted: mostly black");
    assert!(white > 0, "white letters");
    let outside = Rect::new(r.x - 4, r.y - 4, r.w + 8, 4);
    assert_eq!(count(&fb, outside, Gray4::BLACK), 0);
}
