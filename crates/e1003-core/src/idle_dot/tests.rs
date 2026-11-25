use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::*;
use crate::framebuffer::{Area, Frames};

const IDLE_MS: u64 = 120_000;

#[test]
fn dot_state_over_time() {
    assert!(dot_on(true, 0, 0, IDLE_MS), "0 s, no input since boot");
    assert!(dot_on(true, 5_000, 5_000, IDLE_MS), "0 s after an input");
    assert!(dot_on(true, 5_000, 5_000 + 119_000, IDLE_MS), "119 s");
    assert!(!dot_on(true, 5_000, 5_000 + 120_000, IDLE_MS), "120 s");
    assert!(
        !dot_on(true, 0, 120_000, IDLE_MS),
        "120 s, no input since boot"
    );
    assert!(
        dot_on(true, 10_000, 1_000, IDLE_MS),
        "input stamp after now"
    );
}

#[test]
fn dot_is_off_until_touch_is_ready() {
    assert!(!dot_on(false, 0, 0, IDLE_MS), "boot");
    assert!(
        !dot_on(false, 5_000, 6_000, IDLE_MS),
        "input stamp, touch not ready"
    );
    assert!(dot_on(true, 5_000, 6_000, IDLE_MS), "touch ready");
    assert!(
        !dot_on(false, 0, 120_000, IDLE_MS),
        "idle passed, touch not ready"
    );
}

#[test]
fn touch_is_not_ready_before_a_good_read() {
    let state = TouchReady::default();
    assert!(!state.is_ready(), "boot");
    assert!(!dot_on(state.is_ready(), 0, 0, IDLE_MS));
}

#[test]
fn first_good_read_makes_touch_ready() {
    let mut state = TouchReady::default();
    assert_eq!(state.read(false), None, "read error at boot: no change");
    assert!(!state.is_ready());
    assert_eq!(state.read(true), Some(true), "first good read");
    assert!(state.is_ready());
    assert!(dot_on(state.is_ready(), 0, 50, IDLE_MS));
    assert_eq!(state.read(true), None, "next good read: no change");
}

#[test]
fn read_error_makes_touch_not_ready() {
    let mut state = TouchReady::default();
    let _ = state.read(true);
    assert_eq!(state.read(false), Some(false), "read error");
    assert!(!state.is_ready());
    assert!(!dot_on(state.is_ready(), 0, 50, IDLE_MS));
    assert_eq!(state.read(false), None, "next error: no change");
    assert_eq!(state.read(true), Some(true), "good read again");
}

fn frames_with(front_on: bool) -> Frames<alloc::boxed::Box<[u8]>> {
    let mut frames = Frames {
        front: FrameBuffer::new_boxed(),
        back: FrameBuffer::new_boxed(),
    };
    let _ = frames.front.fill_solid(
        &crate::layout::Rect::new(0, 0, 1872, 1404).rectangle(),
        Gray4::WHITE,
    );
    let _ = frames.back.fill_solid(
        &crate::layout::Rect::new(0, 0, 1872, 1404).rectangle(),
        Gray4::WHITE,
    );
    draw_dot(&mut frames.front, front_on);
    frames
}

#[test]
fn dot_pixels() {
    let mut fb = FrameBuffer::new_boxed();
    let grey = Gray4::new(7);
    let _ = fb.fill_solid(&crate::layout::Rect::new(0, 0, 40, 40).rectangle(), grey);
    draw_dot(&mut fb, true);
    assert_eq!(fb.pixel(15, 15), Some(Gray4::BLACK), "centre");
    assert_eq!(
        fb.pixel(8, 8),
        Some(Gray4::WHITE),
        "corner is outside the disc"
    );
    assert_eq!(
        fb.pixel(7, 15),
        Some(grey),
        "outside the square is not touched"
    );
    draw_dot(&mut fb, false);
    assert_eq!(fb.pixel(15, 15), Some(Gray4::WHITE));
    assert_eq!(fb.pixel(22, 15), Some(grey), "right of the square");
}

#[test]
fn dot_is_the_only_damage() {
    for on in [true, false] {
        let mut frames = frames_with(!on);
        draw_dot(&mut frames.back, on);
        let damage = frames.damage();
        assert_ne!(damage.len(), 0);
        let near = Area {
            x: 0,
            y: 0,
            w: 32,
            h: 32,
        };
        for a in &damage {
            assert!(
                near.contains(a.x, a.y) && near.contains(a.x + a.w - 1, a.y + a.h - 1),
                "{a:?}"
            );
        }
    }
}

#[test]
fn same_state_has_no_damage() {
    let mut frames = frames_with(true);
    draw_dot(&mut frames.back, true);
    assert_eq!(frames.damage().len(), 0);
}
