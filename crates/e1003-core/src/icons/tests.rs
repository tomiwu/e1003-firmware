use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{OriginDimensions, Point, Size};
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::shape::{P, Shape, cos, on_circle, sin};
use super::{Icon, Style, draw, icon_size};

/// A 300 x 300 target that records every pixel write, also outside the visible area.
struct Canvas {
    px: Vec<Option<Gray4>>,
    writes: Vec<Point>,
}

const SIDE: i32 = 300;

impl Canvas {
    fn new() -> Self {
        Canvas {
            px: vec![None; 300 * 300],
            writes: Vec::new(),
        }
    }

    fn at(&self, x: i32, y: i32) -> Option<Gray4> {
        let i = usize::try_from(y * SIDE + x).ok()?;
        self.px.get(i).copied().flatten()
    }

    fn count(&self, c: Gray4) -> usize {
        self.px.iter().filter(|p| **p == Some(c)).count()
    }
}

impl OriginDimensions for Canvas {
    fn size(&self) -> Size {
        Size::new(300, 300)
    }
}

impl DrawTarget for Canvas {
    type Color = Gray4;
    type Error = core::convert::Infallible;

    fn draw_iter<I: IntoIterator<Item = Pixel<Gray4>>>(
        &mut self,
        pixels: I,
    ) -> Result<(), Self::Error> {
        for Pixel(p, c) in pixels {
            self.writes.push(p);
            if let Ok(i) = usize::try_from(p.y * SIDE + p.x)
                && let Some(slot) = self.px.get_mut(i)
            {
                *slot = Some(c);
            }
        }
        Ok(())
    }
}

fn all_icons() -> Vec<Icon> {
    vec![
        Icon::Info,
        Icon::Close,
        Icon::Back,
        Icon::Prev,
        Icon::Next,
        Icon::NavFrame,
        Icon::PageDot { current: true },
        Icon::PageDot { current: false },
        Icon::HoldRing { percent: 0 },
        Icon::HoldRing { percent: 50 },
        Icon::HoldRing { percent: 100 },
        Icon::Saved,
        Icon::Skip,
        Icon::Pending,
        Icon::Overdue,
        Icon::Paid,
        Icon::Card,
        Icon::Cake,
        Icon::Battery {
            percent: 0,
            low: false,
        },
        Icon::Battery {
            percent: 60,
            low: false,
        },
        Icon::Battery {
            percent: 15,
            low: true,
        },
        Icon::Wifi { bars: 0 },
        Icon::Wifi { bars: 4 },
        Icon::Offline,
        Icon::Stale,
        Icon::ActivityDot,
    ]
}

#[test]
fn every_icon_draws_only_inside_its_box() {
    for icon in all_icons() {
        for size in [32u16, 64, 88] {
            let mut c = Canvas::new();
            let origin = Point::new(10, 20);
            let bounds = draw(&mut c, icon, origin, size, Style::NORMAL).unwrap();
            assert_eq!(bounds.size, icon_size(icon, size));
            assert_ne!(c.writes.len(), 0, "{icon:?} at {size} draws nothing");
            for p in &c.writes {
                assert!(
                    bounds.contains(*p),
                    "{icon:?} at {size} writes {p:?} outside {bounds:?}"
                );
            }
        }
    }
}

#[test]
fn card_keeps_its_aspect_and_others_are_square() {
    assert_eq!(icon_size(Icon::Card, 64), Size::new(64, 44));
    assert_eq!(icon_size(Icon::Card, 128), Size::new(128, 88));
    assert_eq!(icon_size(Icon::Info, 64), Size::new(64, 64));
}

#[test]
fn size_zero_draws_nothing() {
    let mut c = Canvas::new();
    let b = draw(&mut c, Icon::Info, Point::zero(), 0, Style::NORMAL).unwrap();
    assert_eq!(b.size, Size::zero());
    assert_eq!(c.writes.len(), 0);
}

#[test]
fn close_is_symmetric_and_has_a_black_centre() {
    let mut c = Canvas::new();
    draw(&mut c, Icon::Close, Point::zero(), 56, Style::NORMAL).unwrap();
    assert_eq!(c.at(28, 28), Some(Gray4::BLACK));
    for y in 0..56 {
        for x in 0..56 {
            assert_eq!(c.at(x, y), c.at(55 - x, y), "mirror at {x},{y}");
        }
    }
    assert_eq!(c.at(28, 2), None, "top middle is background");
}

#[test]
fn nav_frame_has_a_4_px_line_and_white_inside() {
    let mut c = Canvas::new();
    draw(&mut c, Icon::NavFrame, Point::zero(), 88, Style::NORMAL).unwrap();
    for x in 0..4 {
        assert_eq!(c.at(x, 44), Some(Gray4::BLACK));
    }
    assert_eq!(c.at(4, 44), Some(Gray4::WHITE));
    assert_eq!(c.at(44, 44), Some(Gray4::WHITE));
    assert_eq!(c.at(0, 0), None, "rounded corner");
}

#[test]
fn overdue_has_a_white_exclamation_mark() {
    let mut c = Canvas::new();
    draw(&mut c, Icon::Overdue, Point::zero(), 100, Style::NORMAL).unwrap();
    assert_eq!(c.at(50, 50), Some(Gray4::WHITE));
    assert_eq!(c.at(50, 77), Some(Gray4::WHITE));
    assert_eq!(c.at(50, 69), Some(Gray4::BLACK), "gap between bar and dot");
    assert_eq!(c.at(20, 85), Some(Gray4::BLACK));
    assert_eq!(c.at(5, 10), None);
}

#[test]
fn paid_uses_the_muted_grey_only() {
    let mut c = Canvas::new();
    draw(&mut c, Icon::Paid, Point::zero(), 64, Style::NORMAL).unwrap();
    assert_eq!(c.count(Gray4::BLACK), 0);
    assert_ne!(c.count(Gray4::new(5)), 0);
}

#[test]
fn hold_ring_progress_grows_with_percent() {
    let white = |percent| {
        let mut c = Canvas::new();
        draw(
            &mut c,
            Icon::HoldRing { percent },
            Point::zero(),
            100,
            Style::INVERTED,
        )
        .unwrap();
        c.count(Gray4::WHITE)
    };
    let (zero, half, full) = (white(0), white(50), white(100));
    assert!(zero < half && half < full, "{zero} {half} {full}");
    assert_eq!(white(100), white(200), "clamped to 100 %");
}

#[test]
fn hold_ring_half_is_the_right_half() {
    let mut c = Canvas::new();
    draw(
        &mut c,
        Icon::HoldRing { percent: 50 },
        Point::zero(),
        100,
        Style::INVERTED,
    )
    .unwrap();
    assert_eq!(c.at(94, 50), Some(Gray4::WHITE), "3 o'clock is done");
    assert_eq!(c.at(6, 50), Some(Gray4::new(5)), "9 o'clock is track only");
}

/// Native battery grid width (body 64 + nub 8).
const BATTERY_NATIVE_W: u16 = 72;
/// Status-bar icon size used for offline / stale (#170).
const STATUS_ICON_S: u16 = 56;

#[test]
fn battery_level_follows_percent() {
    let black = |percent| {
        let mut c = Canvas::new();
        draw(
            &mut c,
            Icon::Battery {
                percent,
                low: false,
            },
            Point::zero(),
            BATTERY_NATIVE_W,
            Style::NORMAL,
        )
        .unwrap();
        c.count(Gray4::BLACK)
    };
    assert!(black(0) < black(50) && black(50) < black(100));
    assert_eq!(black(100), black(255));
}

#[test]
fn low_battery_icon_has_warning_mark_not_fill() {
    let mut low = Canvas::new();
    draw(
        &mut low,
        Icon::Battery {
            percent: 15,
            low: true,
        },
        Point::zero(),
        BATTERY_NATIVE_W,
        Style::NORMAL,
    )
    .unwrap();
    assert_eq!(low.at(32, 10), Some(Gray4::BLACK), "warning stem");
    assert_eq!(low.at(32, 20), None, "gap between stem and dot");
    assert_eq!(low.at(32, 24), Some(Gray4::BLACK), "warning dot");
    assert_eq!(low.at(10, 16), None, "no fill bar when low");
    let mut full = Canvas::new();
    draw(
        &mut full,
        Icon::Battery {
            percent: 80,
            low: false,
        },
        Point::zero(),
        BATTERY_NATIVE_W,
        Style::NORMAL,
    )
    .unwrap();
    assert_eq!(full.at(32, 10), Some(Gray4::BLACK), "80 % fill");
    assert_eq!(full.at(32, 20), Some(Gray4::BLACK), "80 % fill, no gap");
}

#[test]
fn offline_icon_has_no_muted_pixels() {
    let mut c = Canvas::new();
    draw(
        &mut c,
        Icon::Offline,
        Point::zero(),
        STATUS_ICON_S,
        Style::NORMAL,
    )
    .unwrap();
    assert_eq!(c.count(Style::NORMAL.muted), 0, "offline uses ink only");
    assert!(c.count(Gray4::BLACK) > 200);
}

#[test]
fn battery_native_icon_size_is_72_by_32() {
    assert_eq!(
        icon_size(
            Icon::Battery {
                percent: 50,
                low: false,
            },
            BATTERY_NATIVE_W,
        ),
        Size::new(u32::from(BATTERY_NATIVE_W), 32)
    );
}

#[test]
fn wifi_bars_turn_muted_parts_to_ink() {
    let count = |bars| {
        let mut c = Canvas::new();
        draw(
            &mut c,
            Icon::Wifi { bars },
            Point::zero(),
            64,
            Style::NORMAL,
        )
        .unwrap();
        (c.count(Gray4::BLACK), c.count(Gray4::new(5)))
    };
    let (b0, m0) = count(0);
    let (b2, m2) = count(2);
    let (b4, m4) = count(4);
    assert_eq!(b0, 0);
    assert!(b2 > 0 && m2 > 0);
    assert_eq!(m4, 0);
    assert_eq!(b4, m0);
    assert_eq!(count(9), count(4));
}

#[test]
fn page_dots_differ() {
    let mut on = Canvas::new();
    let mut off = Canvas::new();
    draw(
        &mut on,
        Icon::PageDot { current: true },
        Point::zero(),
        16,
        Style::NORMAL,
    )
    .unwrap();
    draw(
        &mut off,
        Icon::PageDot { current: false },
        Point::zero(),
        16,
        Style::NORMAL,
    )
    .unwrap();
    assert_eq!(on.at(8, 8), Some(Gray4::BLACK));
    assert_eq!(off.at(8, 8), Some(Gray4::WHITE));
    assert_eq!(off.at(1, 8), Some(Gray4::BLACK));
}

#[test]
fn sin_and_cos_are_close() {
    let cases = [
        (0.0f32, 0.0f32, 1.0f32),
        (0.5, 0.479_425_5, 0.877_582_6),
        (2.0, 0.909_297_4, -0.416_146_8),
    ];
    for (x, s, c) in cases {
        assert!((sin(x) - s).abs() < 1e-4, "sin {x}");
        assert!((cos(x) - c).abs() < 1e-4, "cos {x}");
        assert!((sin(-x) + s).abs() < 1e-4, "sin -{x}");
    }
    assert!((sin(7.0) - 0.656_986_6).abs() < 1e-4);
    assert!((sin(-7.0) + 0.656_986_6).abs() < 1e-4);
}

#[test]
fn on_circle_goes_clockwise_from_twelve() {
    let c = P(0.0, 0.0);
    let q = on_circle(c, 10.0, 0.25);
    assert!((q.0 - 10.0).abs() < 1e-3 && q.1.abs() < 1e-3);
    let h = on_circle(c, 10.0, 0.5);
    assert!(h.0.abs() < 1e-3 && (h.1 - 10.0).abs() < 1e-3);
}

#[test]
fn shapes_contain_their_centres_and_not_far_points() {
    let far = P(1000.0, 1000.0);
    let shapes = [
        (
            Shape::Disc {
                c: P(5.0, 5.0),
                r: 2.0,
            },
            P(5.0, 5.0),
        ),
        (
            Shape::Ring {
                c: P(5.0, 5.0),
                r: 4.0,
                w: 2.0,
            },
            P(9.0, 5.0),
        ),
        (
            Shape::Tri {
                a: P(0.0, 0.0),
                b: P(10.0, 0.0),
                c: P(0.0, 10.0),
            },
            P(2.0, 2.0),
        ),
        (
            Shape::Fan {
                c: P(0.0, 10.0),
                r: 5.0,
                w: 2.0,
            },
            P(0.0, 5.0),
        ),
        (
            Shape::Seg {
                a: P(0.0, 0.0),
                b: P(0.0, 0.0),
                w: 2.0,
            },
            P(0.5, 0.0),
        ),
    ];
    for (s, inside) in shapes {
        assert!(s.contains(inside), "{s:?}");
        assert!(!s.contains(far), "{s:?}");
    }
    let arc = Shape::Arc {
        c: P(0.0, 0.0),
        r: 10.0,
        w: 2.0,
        frac: 0.0,
    };
    assert!(!arc.contains(P(0.0, -10.0)), "empty arc has no caps");
    let fan = Shape::Fan {
        c: P(0.0, 10.0),
        r: 5.0,
        w: 2.0,
    };
    assert!(
        !fan.contains(P(5.0, 10.0)),
        "fan is only 45 degrees each side"
    );
}

/// The button paints its middle rows as runs (issue 236). The pixels must equal the
/// per-pixel paint of the same shapes for every size, radius and line.
#[test]
fn button_runs_equal_the_per_pixel_paint() {
    use embedded_graphics_core::primitives::Rectangle;
    let (fill, frame) = (Gray4::new(12), Gray4::BLACK);
    for (w, h, radius, line) in [
        (96, 96, 8, 0),
        (200, 96, 8, 4),
        (240, 180, 8, 6),
        (40, 12, 8, 4),
        (30, 16, 8, 0),
        (17, 9, 0, 3),
        (120, 60, 30, 2),
        (9, 250, 2, 6),
    ] {
        let area = Rectangle::new(Point::new(11, 7), Size::new(w, h));
        let mut fast = Canvas::new();
        super::button(&mut fast, area, radius, line, fill, frame).unwrap();
        let mut slow = Canvas::new();
        let (prims, style) = super::button_prims(area, radius, line, fill, frame);
        super::paint(&mut slow, area, 1.0, &prims, style).unwrap();
        assert!(
            fast.px == slow.px,
            "w {w} h {h} radius {radius} line {line}"
        );
        assert!(fast.count(fill) + fast.count(frame) > 0);
    }
}
