use alloc::boxed::Box;

use embedded_graphics_core::pixelcolor::GrayColor;

use super::*;
use crate::clock::DateTime;
use crate::contract::{Date, Time};
use crate::framebuffer::FrameBuffer;
use crate::pattern;
use crate::status;

const SAMPLE: DateTime = DateTime {
    date: Date {
        year: 2031,
        month: 11,
        day: 10,
    },
    time: Time {
        hour: 16,
        minute: 35,
    },
    second: 0,
};

fn view() -> OfflineView {
    OfflineView {
        utc: Some(SAMPLE),
        offline: true,
        dot: true,
        battery: Some(72),
    }
}

#[test]
fn the_screen_covers_the_full_panel_in_white() {
    let fb = render(view());
    assert_eq!(
        fb.pixel(100, 1300).map(|p| p.luma()),
        Some(15),
        "bottom of the panel is white"
    );
    assert_eq!(
        fb.pixel(1800, 100).map(|p| p.luma()),
        Some(15),
        "top right is white"
    );
}

#[test]
fn the_render_is_not_the_grey_bar_test_pattern() {
    let offline = render(view());
    let mut bars = FrameBuffer::new_boxed();
    pattern::grey_bars(&mut bars);
    assert_ne!(
        offline.pixel(100, 700).map(|p| p.luma()),
        bars.pixel(100, 700).map(|p| p.luma()),
        "offline centre differs from bar 0"
    );
    assert_ne!(offline.bytes(), bars.bytes());
}

#[test]
fn without_a_clock_the_screen_shows_the_message_only() {
    let fb = render(OfflineView {
        utc: None,
        offline: true,
        dot: false,
        battery: None,
    });
    let ink = dark_pixels(&fb, crate::layout::Rect::new(400, MESSAGE_Y - 40, 1072, 80));
    assert!(ink > 50, "offline message ink");
    assert_eq!(
        fb.pixel(936, u16::try_from(DATE_Y).unwrap())
            .map(|p| p.luma()),
        Some(15),
        "no date line"
    );
}

fn dark_pixels(fb: &FrameBuffer<Box<[u8]>>, r: crate::layout::Rect) -> usize {
    (r.y..r.y + r.h)
        .flat_map(|y| (r.x..r.x + r.w).map(move |x| (x, y)))
        .filter_map(|(x, y)| fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?))
        .filter(|p| p.luma() < 15)
        .count()
}

#[test]
fn state_hash_changes_with_offline_and_utc_not_with_the_dot() {
    let base = view().state_hash();
    assert_ne!(
        base,
        OfflineView {
            dot: true,
            offline: false,
            ..view()
        }
        .state_hash()
    );
    assert_ne!(
        base,
        OfflineView {
            utc: None,
            ..view()
        }
        .state_hash()
    );
    assert_eq!(
        base,
        OfflineView {
            dot: false,
            ..view()
        }
        .state_hash()
    );
}

#[test]
fn offline_icon_shows_in_the_status_bar() {
    let fb = render(view());
    let x = status::icon_x(0);
    let y = status::ICON_TOP + i32::from(status::ICON_SIZE) / 2;
    assert!(
        fb.pixel(u16::try_from(x + 8).unwrap(), u16::try_from(y).unwrap())
            .is_some_and(|p| p.luma() < 15),
        "offline icon ink"
    );
}

fn render(view: OfflineView) -> FrameBuffer<Box<[u8]>> {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, view);
    fb
}
