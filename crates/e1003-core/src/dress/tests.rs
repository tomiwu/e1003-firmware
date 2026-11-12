//! Dress view drawing tests (#192, #213). Invented data only.

use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::{
    HEADER_H, card_rects, card_side, draw_dress, draw_icon, forbidden_text_bands, icon_px,
};
use crate::contract::{Date, Dress, DressIcon, DressItem, dress_for_today, parse};
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{self, Rect};
use crate::meteogram::draw_meteogram;
use crate::slot::{SlotInput, SlotState, SlotView, draw_slot, slot_view};
use crate::status::fnv1a;

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

const ALL_DRESS: [DressIcon; 12] = [
    DressIcon::Jacket,
    DressIcon::Hat,
    DressIcon::Gloves,
    DressIcon::Umbrella,
    DressIcon::Raincoat,
    DressIcon::Scarf,
    DressIcon::Boots,
    DressIcon::Sunglasses,
    DressIcon::Layer,
    DressIcon::Shorts,
    DressIcon::Tshirt,
    DressIcon::Backpack,
];

fn lower_normal() -> Rect {
    layout::right_column_layout(0, false).lower
}

fn lower_dense() -> Rect {
    layout::right_column_layout(layout::DENSE_SPLIT_EVENT_THRESHOLD, false).lower
}

fn darkest_ink(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, area: Rect) -> u8 {
    let mut best = 15u8;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let (Some(xu), Some(yu)) = (u16::try_from(x).ok(), u16::try_from(y).ok()) else {
                continue;
            };
            let Some(c) = fb.pixel(xu, yu) else {
                continue;
            };
            if c != Gray4::WHITE {
                best = best.min(c.luma());
            }
        }
    }
    best
}

fn dress_fixture() -> crate::contract::Data {
    parse(include_bytes!("../../tests/fixtures/valid/dress-four.json")).unwrap()
}

fn cold_dress() -> Dress {
    Dress {
        date: TODAY,
        temp_c: 2,
        items: vec![
            DressItem {
                icon: DressIcon::Jacket,
                take: true,
            },
            DressItem {
                icon: DressIcon::Hat,
                take: true,
            },
            DressItem {
                icon: DressIcon::Gloves,
                take: true,
            },
            DressItem {
                icon: DressIcon::Scarf,
                take: true,
            },
        ],
    }
}

fn slot_input(
    quote: Option<&crate::contract::Quote>,
    has_weather: bool,
    has_dress: bool,
) -> SlotInput<'_> {
    SlotInput {
        today: TODAY,
        payments: &[],
        quote,
        has_weather,
        has_dress,
        hide_due_card: false,
    }
}

#[test]
fn fixture_draws_four_cards_in_the_slot() {
    let data = dress_fixture();
    let dress = dress_for_today(data.dress.as_ref(), TODAY).unwrap();
    let content = layout::slot_content_rect(lower_normal());
    let mut fb = FrameBuffer::new_boxed();
    draw_dress(&mut fb, dress, content);
    let cards = card_rects(content, dress.items.len());
    assert_eq!(cards.len(), 4);
    for card in cards {
        assert!(darkest_ink(&fb, card) < 12, "card has ink");
        assert!(content.contains(card.x, card.y));
        assert!(content.contains(card.x + card.w - 1, card.y + card.h - 1));
    }
}

#[test]
fn cards_grow_with_the_widget_height() {
    let tall = layout::slot_content_rect(lower_normal());
    let short = layout::slot_content_rect(lower_dense());
    assert_eq!(tall.h, 420);
    assert_eq!(short.h, 314);
    let tall_side = card_side(tall, 4);
    let short_side = card_side(short, 4);
    assert!(tall_side > 120, "2/3 cards grow past the old fixed 120 px");
    assert!(short_side > 120, "3/4 cards grow past the old fixed 120 px");
    assert!(
        tall_side > short_side,
        "taller widget yields larger cards ({tall_side} vs {short_side})"
    );
    assert_eq!(card_rects(tall, 4)[0].h, tall_side);
    assert_eq!(card_rects(short, 4)[0].h, short_side);
}

#[test]
fn cards_fill_at_least_seventy_percent_of_the_width() {
    for lower in [lower_normal(), lower_dense()] {
        let content = layout::slot_content_rect(lower);
        let cards = card_rects(content, 4);
        let span = cards[3].x + cards[3].w - cards[0].x;
        assert!(
            span * 10 >= content.w * 7,
            "cards span {span} of width {}, need ≥ 70 %",
            content.w
        );
    }
}

#[test]
fn header_shows_the_temperature_text() {
    let dress = cold_dress();
    let content = layout::slot_content_rect(lower_normal());
    let mut fb = FrameBuffer::new_boxed();
    draw_dress(&mut fb, &dress, content);
    let header = Rect::new(content.x, content.y, content.w / 2, HEADER_H);
    assert_eq!(
        darkest_ink(&fb, header),
        0,
        "header has black temperature ink"
    );
}

#[test]
fn take_cards_have_a_black_frame() {
    let dress = cold_dress();
    let content = layout::slot_content_rect(lower_normal());
    let mut fb = FrameBuffer::new_boxed();
    draw_dress(&mut fb, &dress, content);
    let card = card_rects(content, 4)[0];
    let edge = Rect::new(card.x, card.y, card.w, 4);
    assert_eq!(darkest_ink(&fb, edge), 0, "take card top edge is black");
}

#[test]
fn forbidden_label_bands_stay_blank() {
    let data = dress_fixture();
    let dress = dress_for_today(data.dress.as_ref(), TODAY).unwrap();
    let content = layout::slot_content_rect(lower_normal());
    let mut fb = FrameBuffer::new_boxed();
    draw_dress(&mut fb, dress, content);
    for band in forbidden_text_bands(content, dress.items.len()) {
        assert_eq!(
            darkest_ink(&fb, band),
            15,
            "forbidden text band has ink at ({}, {})",
            band.x,
            band.y
        );
    }
}

#[test]
fn payload_without_dress_does_not_invent_cards() {
    let data = parse(br#"{"v":1,"month":"2031-03","events":[]}"#).unwrap();
    assert!(data.dress.is_none());
    let content = layout::slot_content_rect(lower_normal());
    let mut fb = FrameBuffer::new_boxed();
    let cards = card_rects(content, 4);
    // Clothes path with no dress block: only the white fill and divider from draw_slot.
    draw_slot(
        &mut fb,
        SlotView::Clothes,
        &slot_input(None, false, false),
        0,
        lower_normal(),
    );
    for card in cards {
        assert_eq!(darkest_ink(&fb, card), 15);
    }
}

#[test]
fn dress_in_payload_keeps_quote_until_weather_open() {
    let data = dress_fixture();
    let input = slot_input(
        data.widgets.as_ref().and_then(|w| w.quote.as_ref()),
        !data.weather_hourly.is_empty(),
        dress_for_today(data.dress.as_ref(), TODAY).is_some(),
    );
    assert_eq!(slot_view(&input, SlotState::default()), SlotView::Quote);
    let open = SlotState {
        lower: crate::slot::LowerWidgetView::Clothes,
        ..SlotState::default()
    };
    assert_eq!(slot_view(&input, open), SlotView::Clothes);
}

#[test]
fn dress_view_stays_inside_slot_and_clear_of_day_list() {
    let data = dress_fixture();
    let dress = dress_for_today(data.dress.as_ref(), TODAY).unwrap();
    let content = layout::slot_content_rect(lower_normal());
    let mut fb = FrameBuffer::new_boxed();
    draw_dress(&mut fb, dress, content);
    let list = layout::right_column_layout(0, false).list;
    let status = layout::WEATHER_BUTTON;
    for card in card_rects(content, dress.items.len()) {
        assert!(list.y + list.h <= card.y, "no overlap with day list");
        assert!(!rects_overlap(status, card), "no overlap with status bar");
    }
}

#[test]
fn divider_pixels_are_present_in_quote_clothes_and_meteogram() {
    let data = dress_fixture();
    let dress = dress_for_today(data.dress.as_ref(), TODAY).unwrap();
    let quote = data.widgets.as_ref().and_then(|w| w.quote.as_ref());
    let lower = lower_normal();
    let content = layout::slot_content_rect(lower);
    let rule_y = u16::try_from(lower.y).unwrap();
    let input = slot_input(quote, true, true);

    let mut quote_fb = FrameBuffer::new_boxed();
    draw_slot(&mut quote_fb, SlotView::Quote, &input, 0, lower);
    assert_eq!(quote_fb.pixel(716, rule_y), Some(Gray4::BLACK), "quote");

    let mut clothes_fb = FrameBuffer::new_boxed();
    draw_slot(&mut clothes_fb, SlotView::Clothes, &input, 0, lower);
    draw_dress(&mut clothes_fb, dress, content);
    assert_eq!(clothes_fb.pixel(716, rule_y), Some(Gray4::BLACK), "clothes");

    let mut weather_fb = FrameBuffer::new_boxed();
    draw_slot(&mut weather_fb, SlotView::Weather, &input, 0, lower);
    draw_meteogram(&mut weather_fb, &data.weather_hourly, content);
    assert_eq!(
        weather_fb.pixel(716, rule_y),
        Some(Gray4::BLACK),
        "meteogram"
    );
}

#[test]
fn every_dress_icon_bitmap_differs_from_the_others_and_from_quote_marks() {
    const SIDE: u16 = 72;
    let mut hashes = BTreeSet::new();
    for icon in ALL_DRESS {
        let h = dress_bitmap_hash(icon, SIDE);
        assert!(
            hashes.insert(h),
            "{icon:?} bitmap collides with another dress icon"
        );
    }
    let quote = quote_marks_hash(SIDE);
    for icon in ALL_DRESS {
        assert_ne!(
            dress_bitmap_hash(icon, SIDE),
            quote,
            "{icon:?} must not match Icon::QuoteMarks"
        );
    }
}

fn dress_bitmap_hash(icon: DressIcon, side: u16) -> u64 {
    let mut fb = FrameBuffer::new_boxed();
    let _ = draw_icon(&mut fb, icon, Point::new(0, 0), side, true);
    hash_square(&fb, side)
}

fn quote_marks_hash(side: u16) -> u64 {
    let mut fb = FrameBuffer::new_boxed();
    let _ = icons::draw(
        &mut fb,
        Icon::QuoteMarks,
        Point::new(0, 0),
        side,
        Style::NORMAL,
    );
    hash_square(&fb, side)
}

fn hash_square(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, side: u16) -> u64 {
    let mut bytes = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let luma = fb.pixel(x, y).map_or(15, |c| c.luma());
            bytes.push(luma);
        }
    }
    fnv1a(&bytes)
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
}

#[test]
fn icon_px_scales_with_the_card_side() {
    assert!(icon_px(200) >= 100);
    assert!(icon_px(120) < icon_px(200));
}
