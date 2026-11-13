use super::*;
use alloc::vec;
use embedded_graphics_core::primitives::{PointsIter, Rectangle};
use proptest::prelude::*;

fn white() -> FrameBuffer<Box<[u8]>> {
    FrameBuffer::new_boxed()
}

fn frames() -> Frames<Box<[u8]>> {
    Frames {
        front: white(),
        back: white(),
    }
}

fn dot(fb: &mut FrameBuffer<Box<[u8]>>, x: i32, y: i32, luma: u8) {
    fb.draw_iter([Pixel(Point::new(x, y), Gray4::new(luma))])
        .unwrap();
}

#[test]
fn new_accepts_only_a_full_frame() {
    let mut buf = vec![0u8; FRAME_BYTES];
    assert!(FrameBuffer::new(buf.as_mut_slice()).is_ok());
    let mut short = vec![0u8; FRAME_BYTES - 1];
    let err = FrameBuffer::new(short.as_mut_slice()).unwrap_err();
    assert_eq!(
        err,
        FrameError::WrongLength {
            actual: FRAME_BYTES - 1
        }
    );
    assert!(alloc::format!("{err}").contains("1314143"));
}

#[test]
fn new_keeps_the_buffer_content() {
    let mut buf = vec![0x5A; FRAME_BYTES];
    let fb = FrameBuffer::new(buf.as_mut_slice()).unwrap();
    assert_eq!(fb.pixel(0, 0), Some(Gray4::new(5)));
    assert_eq!(fb.pixel(1, 0), Some(Gray4::new(0xA)));
}

#[test]
fn size_is_the_panel_size() {
    assert_eq!(white().size(), Size::new(1872, 1404));
    assert_eq!(ROW_BYTES, 936);
}

#[test]
fn left_pixel_is_the_high_nibble() {
    let mut fb = white();
    dot(&mut fb, 0, 0, 0x3);
    dot(&mut fb, 3, 0, 0x7);
    assert_eq!(fb.bytes()[0], 0x3F);
    assert_eq!(fb.bytes()[1], 0xF7);
    assert_eq!(fb.pixel(0, 0), Some(Gray4::new(3)));
    assert_eq!(fb.pixel(3, 0), Some(Gray4::new(7)));
}

#[test]
fn last_pixel_is_the_last_low_nibble() {
    let mut fb = white();
    dot(&mut fb, 1871, 1403, 0);
    assert_eq!(fb.bytes()[FRAME_BYTES - 1], 0xF0);
}

#[test]
fn draw_outside_the_frame_is_clipped() {
    let mut fb = white();
    for (x, y) in [(-1, 0), (0, -1), (1872, 0), (0, 1404), (i32::MAX, i32::MIN)] {
        dot(&mut fb, x, y, 0);
    }
    assert!(fb.bytes().iter().all(|b| *b == 0xFF));
    assert_eq!(fb.pixel(1872, 0), None);
    assert_eq!(fb.pixel(0, 1404), None);
}

#[test]
fn rectangle_across_the_edge_is_clipped() {
    let mut fb = white();
    let rect = Rectangle::new(Point::new(1870, 1402), Size::new(10, 10));
    fb.fill_solid(&rect, Gray4::BLACK).unwrap();
    assert_eq!(fb.pixel(1871, 1403), Some(Gray4::BLACK));
    assert_eq!(fb.pixel(1869, 1403), Some(Gray4::WHITE));
}

#[test]
fn clear_fills_both_nibbles() {
    let mut fb = white();
    fb.clear(Gray4::new(0x6)).unwrap();
    assert!(fb.bytes().iter().all(|b| *b == 0x66));
}

#[test]
fn damage_is_empty_for_equal_frames() {
    assert_eq!(frames().damage(), vec![]);
}

#[test]
fn copy_from_copies_every_byte() {
    let mut f = frames();
    dot(&mut f.back, 8, 8, 0);
    f.front.copy_from(&f.back);
    assert_eq!(f.front.bytes(), f.back.bytes());
}

#[test]
fn damage_of_one_pixel_is_aligned_to_four() {
    let mut f = frames();
    dot(&mut f.back, 5, 10, 0);
    assert_eq!(
        f.damage(),
        vec![Area {
            x: 4,
            y: 10,
            w: 4,
            h: 1
        }]
    );
}

#[test]
fn damage_of_two_far_areas_gives_two_areas() {
    let mut f = frames();
    let top = Rectangle::new(Point::new(10, 20), Size::new(30, 5));
    let bottom = Rectangle::new(Point::new(1801, 1300), Size::new(6, 3));
    f.back.fill_solid(&top, Gray4::BLACK).unwrap();
    f.back.fill_solid(&bottom, Gray4::BLACK).unwrap();
    let expected = vec![
        Area {
            x: 8,
            y: 20,
            w: 32,
            h: 5,
        },
        Area {
            x: 1800,
            y: 1300,
            w: 8,
            h: 3,
        },
    ];
    assert_eq!(f.damage(), expected);
}

#[test]
fn damage_of_the_full_screen_is_one_full_area() {
    let mut f = frames();
    f.back.clear(Gray4::BLACK).unwrap();
    assert_eq!(f.damage(), vec![Area::FULL]);
}

#[test]
fn too_many_areas_give_the_bounding_box() {
    let mut f = frames();
    for i in 0..3 {
        dot(&mut f.back, 100 * i, 10 * i, 0);
    }
    assert_eq!(damage_with_limit(&f.front, &f.back, 3).len(), 3);
    let one = damage_with_limit(&f.front, &f.back, 2);
    assert_eq!(
        one,
        vec![Area {
            x: 0,
            y: 0,
            w: 204,
            h: 21
        }]
    );
}

#[test]
fn commit_copies_only_the_given_areas() {
    let mut f = frames();
    dot(&mut f.back, 0, 0, 0);
    dot(&mut f.back, 1000, 1000, 0);
    let areas = f.damage();
    f.commit(&areas[..1]);
    assert_eq!(f.front.pixel(0, 0), Some(Gray4::BLACK));
    assert_eq!(
        f.damage(),
        vec![Area {
            x: 1000,
            y: 1000,
            w: 4,
            h: 1
        }]
    );
    f.commit(&areas);
    assert_eq!(f.damage(), vec![]);
}

#[test]
fn commit_ignores_parts_outside_the_frame() {
    let mut f = frames();
    f.back.clear(Gray4::BLACK).unwrap();
    f.commit(&[Area {
        x: 1868,
        y: 1400,
        w: 100,
        h: 100,
    }]);
    assert_eq!(f.front.pixel(1871, 1403), Some(Gray4::BLACK));
    assert_eq!(f.front.pixel(1867, 1403), Some(Gray4::WHITE));
    f.commit(&[Area {
        x: 2000,
        y: 0,
        w: 4,
        h: 1,
    }]);
}

#[test]
fn area_contains_checks_all_edges() {
    let a = Area {
        x: 4,
        y: 2,
        w: 4,
        h: 2,
    };
    assert!(a.contains(4, 2) && a.contains(7, 3));
    assert!(!a.contains(3, 2) && !a.contains(8, 2));
    assert!(!a.contains(4, 1) && !a.contains(4, 4));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn damage_covers_every_changed_pixel(
        points in proptest::collection::vec((0u16..WIDTH, 0u16..HEIGHT, 0u8..15), 1..40)
    ) {
        let mut f = frames();
        for (x, y, luma) in &points {
            dot(&mut f.back, i32::from(*x), i32::from(*y), *luma);
        }
        let areas = f.damage();
        prop_assert!(!areas.is_empty() && areas.len() <= MAX_AREAS);
        for a in &areas {
            prop_assert!(a.x % 4 == 0 && a.w % 4 == 0);
            prop_assert!(a.right() <= usize::from(WIDTH) && a.bottom() <= usize::from(HEIGHT));
        }
        for (x, y, _) in &points {
            prop_assert!(areas.iter().any(|a| a.contains(*x, *y)));
        }
        f.commit(&areas);
        prop_assert!(f.damage().is_empty());
    }
}

#[test]
fn damage_in_keeps_only_changed_rows_inside_the_region() {
    let mut f = frames();
    dot(&mut f.back, 700, 200, 0);
    dot(&mut f.back, 701, 201, 0);
    dot(&mut f.back, 100, 300, 0);
    dot(&mut f.back, 900, 1300, 0);
    let region = Area {
        x: 682,
        y: 114,
        w: 1190,
        h: 1000,
    };
    assert_eq!(
        damage_in(&f.front, &f.back, region),
        vec![Area {
            x: 700,
            y: 200,
            w: 4,
            h: 2
        }]
    );
}

#[test]
fn damage_in_gives_nothing_for_an_unchanged_or_empty_region() {
    let mut f = frames();
    dot(&mut f.back, 10, 10, 0);
    let region = Area {
        x: 800,
        y: 0,
        w: 100,
        h: 100,
    };
    assert_eq!(damage_in(&f.front, &f.back, region), vec![]);
    let outside = Area {
        x: 1800,
        y: 1400,
        w: 200,
        h: 200,
    };
    assert_eq!(damage_in(&f.front, &f.back, outside), vec![]);
}

/// Bytes that the controller loads for `areas` (4 bpp).
fn load_bytes(areas: &[Area]) -> usize {
    areas
        .iter()
        .map(|a| usize::from(a.w) / 2 * usize::from(a.h))
        .sum()
}

/// Fills `rects` (x, y, w, h) black in `fb`.
fn fill_black(fb: &mut FrameBuffer<Box<[u8]>>, rects: &[(u16, u16, u16, u16)]) {
    for &(x, y, w, h) in rects {
        let r = Rectangle::new(
            Point::new(i32::from(x), i32::from(y)),
            Size::new(u32::from(w), u32::from(h)),
        );
        fb.fill_solid(&r, Gray4::BLACK).unwrap();
    }
}

/// The right column of the home screen (the list and the lower widget).
const RIGHT: Area = Area {
    x: 716,
    y: 116,
    w: 1120,
    h: 1272,
};

/// Asserts that a commit of `areas` copies every changed pixel of `f`.
fn assert_sends_every_change(f: &Frames<Box<[u8]>>, areas: &[Area]) {
    let mut sent = frames();
    sent.back.copy_from(&f.back);
    sent.commit(areas);
    assert_eq!(
        sent.front.bytes(),
        f.back.bytes(),
        "every changed pixel is sent"
    );
}

/// A day list with many changed text lines (issues 246, 251: on live data the lines became
/// one bounding box of about 710 KB). Each line far from the next is one load of its own,
/// and no gap row is sent.
#[test]
fn damage_in_with_many_lines_sends_each_line_on_its_own() {
    let mut f = frames();
    let lines: Vec<(u16, u16, u16, u16)> = (0..12_u16)
        .map(|i| (740, 130 + i * 70 + if i % 2 == 0 { 0 } else { 6 }, 1060, 18))
        .chain([(740, 1200, 1060, 20)])
        .collect();
    fill_black(&mut f.back, &lines);
    let areas = damage_in(&f.front, &f.back, RIGHT);
    let expected: Vec<Area> = lines
        .iter()
        .map(|&(x, y, w, h)| Area { x, y, w, h })
        .collect();
    assert_eq!(areas, expected);
    assert_sends_every_change(&f, &areas);
}

/// Text rows with a wide unchanged gap between two columns (time and title): two loads, and
/// the gap is not sent (issue 251).
#[test]
fn damage_in_splits_a_band_at_a_wide_unchanged_column_gap() {
    let mut f = frames();
    fill_black(&mut f.back, &[(740, 300, 60, 36), (1200, 300, 200, 36)]);
    let areas = damage_in(&f.front, &f.back, RIGHT);
    assert_eq!(
        areas,
        vec![
            Area {
                x: 740,
                y: 300,
                w: 60,
                h: 36
            },
            Area {
                x: 1200,
                y: 300,
                w: 200,
                h: 36
            },
        ]
    );
    assert_sends_every_change(&f, &areas);
}

/// A narrow column gap or a short band costs less than one more load: one area.
#[test]
fn damage_in_keeps_a_narrow_gap_in_one_area() {
    let mut f = frames();
    fill_black(&mut f.back, &[(740, 300, 60, 36), (816, 300, 200, 36)]);
    fill_black(&mut f.back, &[(740, 600, 60, 2), (1200, 600, 200, 2)]);
    let areas = damage_in(&f.front, &f.back, RIGHT);
    assert_eq!(
        areas,
        vec![
            Area {
                x: 740,
                y: 300,
                w: 276,
                h: 36
            },
            Area {
                x: 740,
                y: 600,
                w: 660,
                h: 2
            },
        ]
    );
}

/// A full-width separator line above narrow text rows (a day list row): the separator and
/// the text are two loads, so the text rows do not take the separator width (issue 251).
#[test]
fn damage_in_splits_rows_where_the_changed_width_changes() {
    let mut f = frames();
    fill_black(&mut f.back, &[(716, 400, 1120, 2), (740, 402, 400, 36)]);
    let areas = damage_in(&f.front, &f.back, RIGHT);
    assert_eq!(
        areas,
        vec![
            Area {
                x: 716,
                y: 400,
                w: 1120,
                h: 2
            },
            Area {
                x: 740,
                y: 402,
                w: 400,
                h: 36
            },
        ]
    );
    assert_sends_every_change(&f, &areas);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Every changed pixel of the region is in a load, and the loads never send more bytes
    /// than the bounding box of the changes.
    #[test]
    fn damage_in_sends_every_change_and_not_more_than_the_bounding_box(
        rects in proptest::collection::vec(
            (716_u16..1800, 116_u16..1380, 1_u16..120, 1_u16..60), 1..12)
    ) {
        let mut f = frames();
        let rects: Vec<(u16, u16, u16, u16)> = rects
            .into_iter()
            .map(|(x, y, w, h)| (x, y, w.min(1836 - x), h.min(1388 - y)))
            .collect();
        fill_black(&mut f.back, &rects);
        let areas = damage_in(&f.front, &f.back, RIGHT);
        let bounding = damage_with_limit(&f.front, &f.back, 1);
        prop_assert!(load_bytes(&areas) <= load_bytes(&bounding));
        let mut sent = frames();
        sent.back.copy_from(&f.back);
        sent.commit(&areas);
        prop_assert_eq!(sent.front.bytes(), f.back.bytes());
    }
}

proptest! {
    #[test]
    fn damage_in_is_four_aligned_and_inside_the_aligned_region(
        x in 0_u16..1800, y in 0_u16..1400, rx in 0_u16..1700, w in 1_u16..170,
    ) {
        let mut f = frames();
        dot(&mut f.back, i32::from(x), i32::from(y), 0);
        let region = Area { x: rx, y: 0, w, h: HEIGHT };
        for a in damage_in(&f.front, &f.back, region) {
            prop_assert_eq!(a.x % 4, 0);
            prop_assert_eq!(a.w % 4, 0);
            prop_assert!(a.x >= rx / 4 * 4);
            prop_assert!(usize::from(a.x + a.w) <= (usize::from(rx + w)).next_multiple_of(4));
            prop_assert!(a.contains(x, y));
        }
    }
}

/// The per-pixel fill that `fill_solid` replaces (issue 236).
fn fill_by_pixel(fb: &mut FrameBuffer<Box<[u8]>>, area: &Rectangle, luma: u8) {
    let pixels = area.points().map(|p| Pixel(p, Gray4::new(luma)));
    fb.draw_iter(pixels).unwrap();
}

/// A frame with a different grey in each pixel pair, so a wrong nibble shows.
fn patterned() -> FrameBuffer<Box<[u8]>> {
    let bytes: Vec<u8> = (0..FRAME_BYTES)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    FrameBuffer::new(bytes.into_boxed_slice()).unwrap()
}

#[test]
fn fill_solid_handles_odd_edges_and_one_pixel() {
    for (x, w) in [(3, 1), (2, 1), (3, 2), (2, 3), (1, 6), (0, 1872)] {
        let area = Rectangle::new(Point::new(x, 5), Size::new(w, 2));
        let (mut fast, mut slow) = (patterned(), patterned());
        fast.fill_solid(&area, Gray4::new(6)).unwrap();
        fill_by_pixel(&mut slow, &area, 6);
        assert_eq!(fast.bytes(), slow.bytes(), "x {x} w {w}");
    }
}

#[test]
fn fill_solid_outside_the_frame_changes_nothing() {
    let mut fb = patterned();
    for (x, y) in [(-50, 10), (1872, 10), (10, -50), (10, 1404)] {
        let area = Rectangle::new(Point::new(x, y), Size::new(40, 40));
        fb.fill_solid(&area, Gray4::BLACK).unwrap();
    }
    fb.fill_solid(
        &Rectangle::new(Point::new(8, 8), Size::zero()),
        Gray4::BLACK,
    )
    .unwrap();
    assert_eq!(fb.bytes(), patterned().bytes());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    #[test]
    fn fill_solid_equals_the_per_pixel_fill(
        x in -40..1900_i32, y in -40..1440_i32, w in 0..90_u32, h in 0..40_u32, luma in 0..16_u8,
    ) {
        let area = Rectangle::new(Point::new(x, y), Size::new(w, h));
        let (mut fast, mut slow) = (patterned(), patterned());
        fast.fill_solid(&area, Gray4::new(luma)).unwrap();
        fill_by_pixel(&mut slow, &area, luma);
        prop_assert_eq!(fast.bytes(), slow.bytes());
    }
}
