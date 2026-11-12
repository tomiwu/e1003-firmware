//! Dress view drawing tests (#192). Invented data only.

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::{card_rects, draw_dress, forbidden_text_bands};
use crate::contract::{Date, dress_for_today, parse};
use crate::framebuffer::FrameBuffer;
use crate::layout::{self, Rect};
use crate::slot::{SlotInput, SlotState, SlotView, draw_slot, slot_view};

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

fn lower() -> Rect {
    layout::right_column_layout(0, false).lower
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

#[test]
fn fixture_draws_four_cards_in_the_slot() {
    let data = dress_fixture();
    let dress = dress_for_today(data.dress.as_ref(), TODAY).unwrap();
    let content = layout::slot_content_rect(lower());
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
fn forbidden_label_bands_stay_blank() {
    let data = dress_fixture();
    let dress = dress_for_today(data.dress.as_ref(), TODAY).unwrap();
    let content = layout::slot_content_rect(lower());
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
    let content = layout::slot_content_rect(lower());
    let mut fb = FrameBuffer::new_boxed();
    let cards = card_rects(content, 4);
    draw_slot(
        &mut fb,
        SlotView::Quote,
        &SlotInput {
            today: TODAY,
            payments: &[],
            quote: None,
            has_weather: false,
            has_dress: false,
            hide_due_card: false,
        },
        0,
        lower(),
    );
    for card in cards {
        assert_eq!(darkest_ink(&fb, card), 15);
    }
}

#[test]
fn dress_in_payload_keeps_quote_until_weather_open() {
    let data = dress_fixture();
    let input = SlotInput {
        today: TODAY,
        payments: &[],
        quote: data.widgets.as_ref().and_then(|w| w.quote.as_ref()),
        has_weather: !data.weather_hourly.is_empty(),
        has_dress: dress_for_today(data.dress.as_ref(), TODAY).is_some(),
        hide_due_card: false,
    };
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
    let content = layout::slot_content_rect(lower());
    let mut fb = FrameBuffer::new_boxed();
    draw_dress(&mut fb, dress, content);
    let list = layout::right_column_layout(0, false).list;
    let status = layout::WEATHER_BUTTON;
    for card in card_rects(content, dress.items.len()) {
        assert!(list.y + list.h <= card.y, "no overlap with day list");
        assert!(!status.intersects(card), "no overlap with status bar");
    }
}

trait Intersects {
    fn intersects(self, other: Rect) -> bool;
}

impl Intersects for Rect {
    fn intersects(self, other: Rect) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }
}
