use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::*;
use crate::contract::WeatherNow;
use crate::framebuffer::{FrameBuffer, WIDTH};
use crate::layout::{METEOGRAM_CHIP, MONTH_TITLE, QUOTE_CHIP, Rect, WEATHER_BUTTON};
use crate::status::{
    BATTERY_ICON_H, BATTERY_ICON_W, BATTERY_PERCENT_FONT, BATTERY_TEXT_GAP, BATTERY_TOP, BATTERY_X,
    PANEL_MARGIN,
};
use crate::text;

const NOW: WeatherNow = WeatherNow {
    code: 61,
    temp_c: 7,
    wind_kmh: None,
};

fn framed_rect(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, chip: Rect) -> Option<Rect> {
    let inner = Rect::new(chip.x + 4, chip.y + 4, chip.w - 8, chip.h - 8);
    let mut black = 0usize;
    let mut white = 0usize;
    for y in inner.y..inner.y + inner.h {
        for x in inner.x..inner.x + inner.w {
            match fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?) {
                Some(Gray4::BLACK) => black += 1,
                Some(Gray4::WHITE) => white += 1,
                _ => {}
            }
        }
    }
    let fill = black > white * 4 && black > 800;
    fill.then_some(inner)
}

fn temp_ink_in_weather(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>) -> bool {
    let label = weather_now::temp_text(NOW.temp_c);
    let w = i32::try_from(text::measure(FontId::TempTop, &label)).unwrap();
    let icon = i32::from(ICON);
    let total = icon + GAP + w;
    let x = WEATHER_BUTTON.x + (WEATHER_BUTTON.w - total) / 2 + icon + GAP;
    let (_, cy) = WEATHER_BUTTON.centre();
    let baseline = text::centre_baseline(FontId::TempTop, cy);
    (0..w).any(|dx| {
        let px = x + dx;
        let Ok(ux) = u16::try_from(px) else {
            return false;
        };
        (baseline - 8..baseline + 4).any(|y| {
            let uy = u16::try_from(y).ok();
            uy.is_some_and(|yy| fb.pixel(ux, yy) == Some(Gray4::BLACK))
        })
    })
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[test]
fn quote_view_framed_quote_and_plain_weather_with_temperature() {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Some(NOW), true, LowerWidgetView::Quote);
    assert!(framed_rect(&fb, QUOTE_CHIP).is_some(), "quote frame");
    assert!(
        framed_rect(&fb, WEATHER_BUTTON).is_none(),
        "weather no frame"
    );
    assert!(
        framed_rect(&fb, METEOGRAM_CHIP).is_none(),
        "meteogram no frame"
    );
    assert!(temp_ink_in_weather(&fb), "temperature on weather chip");
    assert!(dark_pixels(&fb, METEOGRAM_CHIP) > 0, "meteogram curve");
}

#[test]
fn clothes_view_frames_only_the_weather_chip() {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Some(NOW), true, LowerWidgetView::Clothes);
    assert!(framed_rect(&fb, WEATHER_BUTTON).is_some(), "weather frame");
    assert!(framed_rect(&fb, QUOTE_CHIP).is_none(), "quote no frame");
    assert!(
        framed_rect(&fb, METEOGRAM_CHIP).is_none(),
        "meteogram no frame"
    );
}

#[test]
fn meteogram_view_frames_only_the_meteogram_chip_issue_194() {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Some(NOW), true, LowerWidgetView::Meteogram);
    assert!(
        framed_rect(&fb, METEOGRAM_CHIP).is_some(),
        "meteogram frame"
    );
    assert!(
        framed_rect(&fb, WEATHER_BUTTON).is_none(),
        "weather no frame"
    );
    assert!(framed_rect(&fb, QUOTE_CHIP).is_none(), "quote no frame");
}

#[test]
fn meteogram_chip_is_empty_without_hourly_weather() {
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.fill_solid(&METEOGRAM_CHIP.rectangle(), Gray4::BLACK);
    draw(&mut fb, Some(NOW), false, LowerWidgetView::Quote);
    assert_eq!(dark_pixels(&fb, METEOGRAM_CHIP), 0);
}

#[test]
fn chip_hit_targets_are_at_least_56_px_in_the_status_bar() {
    for chip in chip_rects() {
        assert!(chip.w >= 56 && chip.h >= 56, "{chip:?}");
        assert!(chip.y + chip.h <= 110, "above the top rule {chip:?}");
        assert_eq!(chip.x % 4, 0, "4 px aligned {chip:?}");
    }
    const { assert!(QUOTE_CHIP.x < WEATHER_BUTTON.x && WEATHER_BUTTON.x < METEOGRAM_CHIP.x) };
}

fn dark_pixels(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, chip: Rect) -> usize {
    chip_pixels(fb, chip).iter().filter(|l| **l < 8).count()
}

#[test]
fn chips_do_not_overlap_month_title_wifi_or_battery() {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Some(NOW), true, LowerWidgetView::Quote);
    let battery = Rect::new(
        BATTERY_X,
        BATTERY_TOP,
        i32::from(BATTERY_ICON_W),
        i32::from(BATTERY_ICON_H),
    );
    let label_w = i32::try_from(text::measure(BATTERY_PERCENT_FONT, "80")).unwrap();
    let percent = Rect::new(
        BATTERY_X - BATTERY_TEXT_GAP - label_w,
        BATTERY_TOP,
        label_w,
        i32::from(BATTERY_ICON_H),
    );
    for chip in chip_rects() {
        assert!(!rects_overlap(chip, MONTH_TITLE), "month {chip:?}");
        assert!(!rects_overlap(chip, battery), "battery {chip:?}");
        assert!(!rects_overlap(chip, percent), "percent {chip:?}");
        assert!(chip.x + chip.w <= i32::from(WIDTH) - PANEL_MARGIN);
    }
    assert!(!rects_overlap(QUOTE_CHIP, WEATHER_BUTTON));
    assert!(!rects_overlap(WEATHER_BUTTON, METEOGRAM_CHIP));
}

#[test]
fn split_change_gives_chips_list_and_lower_not_the_stack() {
    use crate::layout::{RIGHT_COLUMN_STACK, RightColumnSplit, right_column_layout};
    let before = RightColumnSplit::Dense;
    let after = right_column_layout(10, true);
    assert_eq!(after.split, RightColumnSplit::Normal);
    let rects = chip_slot_and_list_if_split_changed(before, after.list, after.lower, after.split);
    assert_eq!(
        rects,
        alloc::vec![
            QUOTE_CHIP,
            WEATHER_BUTTON,
            METEOGRAM_CHIP,
            after.lower,
            after.list
        ]
    );
    assert!(!rects.contains(&RIGHT_COLUMN_STACK));
}

#[test]
fn status_bar_view_and_log_lines() {
    assert_eq!(
        LowerWidgetView::Quote.status_bar_view(),
        StatusBarView::Quote
    );
    assert_eq!(
        LowerWidgetView::Meteogram.status_bar_view(),
        StatusBarView::Meteogram
    );
    assert_eq!(
        LowerWidgetView::Clothes.status_bar_view(),
        StatusBarView::Weather
    );
    assert_eq!(
        status_bar_view_log(StatusBarView::Quote),
        "status: view quote"
    );
    assert_eq!(
        status_bar_view_log(StatusBarView::Weather),
        "status: view weather"
    );
    assert_eq!(
        status_bar_view_log(StatusBarView::Meteogram),
        "status: view meteogram"
    );
}

fn chip_pixels(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, chip: Rect) -> alloc::vec::Vec<u8> {
    let mut out = alloc::vec::Vec::new();
    for y in chip.y..chip.y + chip.h {
        for x in chip.x..chip.x + chip.w {
            let luma = fb
                .pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap())
                .map_or(0, |p| p.luma());
            out.push(luma);
        }
    }
    out
}

/// Draw `lower` on a clean buffer and on a buffer with `chip` pre-filled black; the chip
/// rectangles must match (issue 229: inactive chips clear before the glyph).
fn assert_chip_clears_dark_fill(chip: Rect, lower: LowerWidgetView, label: &str) {
    let mut on_white = FrameBuffer::new_boxed();
    draw(&mut on_white, Some(NOW), true, lower);

    let mut on_dark = FrameBuffer::new_boxed();
    let _ = on_dark.fill_solid(&chip.rectangle(), Gray4::BLACK);
    draw(&mut on_dark, Some(NOW), true, lower);

    assert_eq!(
        chip_pixels(&on_dark, chip),
        chip_pixels(&on_white, chip),
        "{label}"
    );
}

#[test]
fn inactive_chip_clears_dark_fill_before_glyph() {
    assert_chip_clears_dark_fill(
        QUOTE_CHIP,
        LowerWidgetView::Clothes,
        "inactive quote chip must clear its rectangle",
    );
    assert_chip_clears_dark_fill(
        WEATHER_BUTTON,
        LowerWidgetView::Quote,
        "inactive weather chip must clear its rectangle",
    );
    assert_chip_clears_dark_fill(
        METEOGRAM_CHIP,
        LowerWidgetView::Clothes,
        "inactive meteogram chip must clear its rectangle",
    );
}
