//! Icon atlas tests (#226): bitmaps, outline features and the header size. Invented data only.

use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::atlas::{self, Bitmap, SIDE};
use super::{HEADER_FONT, HEADER_MARK, draw_dress, draw_icon, header_mark_origin};
use crate::contract::{Date, Dress, DressIcon, DressItem, MAX_DRESS_ITEMS};
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout;
use crate::status::fnv1a;
use crate::text::{self, FontId};

/// Every icon with the minimum black regions and enclosed white holes of its outline.
///
/// A plain blob has 1 region and 0 holes, so it fails every row.
const FEATURES: [(DressIcon, usize, usize); MAX_DRESS_ITEMS] = [
    // Collar and zip split the body into closed halves.
    (DressIcon::Jacket, 1, 3),
    // Fold band with ribs and the dome.
    (DressIcon::Hat, 1, 5),
    // Hand with fingers, thumb (closed by the palm line) and cuff.
    (DressIcon::Gloves, 1, 3),
    // Loop, neck opening and 2 ends; 6 fringe strips are loose regions.
    (DressIcon::Scarf, 7, 4),
    (DressIcon::Umbrella, 1, 2),
    // Buttons are loose regions.
    (DressIcon::Raincoat, 4, 2),
    (DressIcon::Boots, 1, 2),
    // Glints in the 2 lenses.
    (DressIcon::Sunglasses, 1, 2),
    // Ribbed cuffs and hem.
    (DressIcon::Layer, 1, 11),
    (DressIcon::Shorts, 1, 7),
    (DressIcon::Tshirt, 1, 2),
    (DressIcon::Backpack, 3, 4),
];

fn all_icons() -> impl Iterator<Item = DressIcon> {
    FEATURES.iter().map(|(icon, _, _)| *icon)
}

fn cells(bitmap: &Bitmap) -> Vec<bool> {
    (0..SIDE)
        .flat_map(|y| (0..SIDE).map(move |x| bitmap.ink(x, y)))
        .collect()
}

fn bitmap_hash(bitmap: &Bitmap) -> u64 {
    let bytes: Vec<u8> = cells(bitmap).into_iter().map(u8::from).collect();
    fnv1a(&bytes)
}

/// Grid neighbours of cell `i`: 4 sides, plus the 4 corners when `diagonal`.
fn neighbours(i: usize, diagonal: bool) -> Vec<usize> {
    let side = i32::from(SIDE);
    let (x, y) = (
        i32::try_from(i).unwrap() % side,
        i32::try_from(i).unwrap() / side,
    );
    let mut steps = vec![(1, 0), (-1, 0), (0, 1), (0, -1)];
    if diagonal {
        steps.extend([(1, 1), (1, -1), (-1, 1), (-1, -1)]);
    }
    steps
        .into_iter()
        .map(|(dx, dy)| (x + dx, y + dy))
        .filter(|&(nx, ny)| (0..side).contains(&nx) && (0..side).contains(&ny))
        .map(|(nx, ny)| usize::try_from(ny * side + nx).unwrap())
        .collect()
}

/// Connected areas of cells equal to `ink`. Each item tells if the area touches the edge.
fn areas(grid: &[bool], ink: bool) -> Vec<bool> {
    let side = usize::from(SIDE);
    let mut seen = vec![false; grid.len()];
    let mut out = Vec::new();
    for start in 0..grid.len() {
        if grid[start] != ink || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut edge = false;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % side, i / side);
            edge |= x == 0 || y == 0 || x == side - 1 || y == side - 1;
            for n in neighbours(i, ink) {
                if grid[n] == ink && !seen[n] {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
        out.push(edge);
    }
    out
}

/// Black regions (8-connected) and enclosed white holes (4-connected).
fn topology(bitmap: &Bitmap) -> (usize, usize) {
    let grid = cells(bitmap);
    let regions = areas(&grid, true).len();
    let holes = areas(&grid, false).into_iter().filter(|edge| !edge).count();
    (regions, holes)
}

fn screen_hash(draw: impl FnOnce(&mut FrameBuffer<Box<[u8]>>), side: u16) -> u64 {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb);
    let mut bytes = Vec::new();
    for y in 0..side {
        for x in 0..side {
            bytes.push(fb.pixel(x, y).map_or(15, |c| c.luma()));
        }
    }
    fnv1a(&bytes)
}

#[test]
fn every_dress_icon_maps_to_a_square_atlas_bitmap() {
    for icon in all_icons() {
        let bitmap = atlas::for_icon(icon);
        assert!(
            bitmap.is_well_formed(),
            "{icon:?} rows are not {SIDE} x {SIDE}"
        );
        let ink = cells(bitmap).into_iter().filter(|c| *c).count();
        let total = usize::from(SIDE) * usize::from(SIDE);
        assert!(ink * 20 > total, "{icon:?} has too little ink");
        assert!(ink * 2 < total, "{icon:?} is a filled block");
    }
    assert!(atlas::HANGER.is_well_formed());
}

#[test]
fn atlas_bitmaps_differ_from_each_other_and_from_the_header_mark() {
    let mut hashes = BTreeSet::new();
    assert!(hashes.insert(bitmap_hash(&atlas::HANGER)));
    for icon in all_icons() {
        let h = bitmap_hash(atlas::for_icon(icon));
        assert!(
            hashes.insert(h),
            "{icon:?} bitmap collides with another bitmap"
        );
    }
}

#[test]
fn drawn_icons_differ_from_quote_marks_at_card_size() {
    const SIDE_PX: u16 = 128;
    let quote = screen_hash(
        |fb| {
            let _ = icons::draw(fb, Icon::QuoteMarks, Point::zero(), SIDE_PX, Style::NORMAL);
        },
        SIDE_PX,
    );
    for icon in all_icons() {
        let h = screen_hash(
            |fb| {
                let _ = draw_icon(fb, icon, Point::zero(), SIDE_PX, true);
            },
            SIDE_PX,
        );
        assert_ne!(h, quote, "{icon:?} must not match Icon::QuoteMarks");
    }
}

#[test]
fn each_bitmap_has_the_regions_and_holes_of_its_outline() {
    for (icon, min_regions, min_holes) in FEATURES {
        let (regions, holes) = topology(atlas::for_icon(icon));
        assert!(
            regions >= min_regions,
            "{icon:?}: {regions} black regions, need {min_regions}"
        );
        assert!(
            holes >= min_holes,
            "{icon:?}: {holes} holes, need {min_holes}"
        );
    }
}

#[test]
fn topology_rejects_a_plain_blob() {
    let row = "........################........";
    let blob = Bitmap([row; SIDE as usize]);
    assert_eq!(topology(&blob), (1, 0));
    assert!(FEATURES.iter().all(|&(_, r, h)| r > 1 || h > 0));
}

#[test]
fn header_text_is_at_least_the_day_list_title_size() {
    let header = text::px(HEADER_FONT);
    assert!(header >= text::px(FontId::DayHeader), "header {header} px");
    assert!(header >= text::px(FontId::EventTitle), "header {header} px");
    let cap = i32::from(header) * 7 / 10;
    let rows: Vec<u16> = (0..SIDE)
        .filter(|&y| (0..SIDE).any(|x| atlas::HANGER.ink(x, y)))
        .collect();
    let (first, last) = (i32::from(rows[0]), i32::from(rows[rows.len() - 1]));
    let mark = i32::from(HEADER_MARK);
    let side = i32::from(SIDE);
    let ink = (last + 1) * mark / side - first * mark / side;
    assert!(
        (ink - cap).abs() <= 2,
        "mark ink {ink} px, text cap {cap} px"
    );
    assert_eq!(last, side - 1, "the mark stands on the text baseline");
}

#[test]
fn header_mark_is_the_hanger_not_the_jacket() {
    let dress = Dress {
        date: Date {
            year: 2031,
            month: 3,
            day: 10,
        },
        temp_c: 2,
        items: vec![DressItem {
            icon: DressIcon::Jacket,
            take: true,
        }],
    };
    let content = layout::slot_content_rect(layout::right_column_layout(0, false).lower);
    let mut fb = FrameBuffer::new_boxed();
    draw_dress(&mut fb, &dress, content);
    let (x0, y0) = header_mark_origin(content);
    let mut seen_ink = false;
    for y in 0..HEADER_MARK {
        for x in 0..HEADER_MARK {
            let (sx, sy) = atlas::source(x, y, HEADER_MARK);
            let want = atlas::HANGER.ink(sx, sy);
            let px = u16::try_from(x0).unwrap() + x;
            let py = u16::try_from(y0).unwrap() + y;
            let got = fb.pixel(px, py) == Some(Gray4::BLACK);
            assert_eq!(got, want, "header mark pixel ({x}, {y})");
            seen_ink |= want;
        }
    }
    assert!(seen_ink);
}

/// The per-pixel blit that the block blit replaces (issue 236).
fn blit_by_pixel(fb: &mut FrameBuffer<Box<[u8]>>, bitmap: &Bitmap, origin: Point, side: u16) {
    use embedded_graphics_core::Pixel;
    use embedded_graphics_core::draw_target::DrawTarget;
    let pixels = (0..side)
        .flat_map(|y| (0..side).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let (sx, sy) = atlas::source(x, y, side);
            bitmap.ink(sx, sy)
        })
        .map(|(x, y)| {
            Pixel(
                origin + Point::new(i32::from(x), i32::from(y)),
                Gray4::BLACK,
            )
        });
    fb.draw_iter(pixels).unwrap();
}

/// The block blit sets the same pixels as the per-pixel blit, at every size (issue 236).
#[test]
fn block_blit_equals_the_per_pixel_blit_at_every_size() {
    let origin = Point::new(701, 33);
    for (i, icon) in all_icons().enumerate() {
        for side in (0..=260_u16).filter(|s| *s < 70 || usize::from(*s) % 12 == i) {
            let mut fast = FrameBuffer::new_boxed();
            let _ = draw_icon(&mut fast, icon, origin, side, true);
            let mut slow = FrameBuffer::new_boxed();
            blit_by_pixel(&mut slow, atlas::for_icon(icon), origin, side);
            assert!(fast.bytes() == slow.bytes(), "{icon:?} side {side}");
        }
    }
}
