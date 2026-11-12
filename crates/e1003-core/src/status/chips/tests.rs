use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::*;
use crate::contract::WeatherNow;
use crate::framebuffer::{FrameBuffer, WIDTH};
use crate::layout::{MONTH_TITLE, Rect, WEATHER_BUTTON};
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
    draw(&mut fb, Some(NOW), LowerWidgetView::Quote);
    assert!(framed_rect(&fb, QUOTE_CHIP).is_some(), "quote frame");
    assert!(
        framed_rect(&fb, WEATHER_BUTTON).is_none(),
        "weather no frame"
    );
    assert!(temp_ink_in_weather(&fb), "temperature on weather chip");
}

#[test]
fn weather_view_framed_weather_and_plain_quote() {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Some(NOW), LowerWidgetView::Meteogram);
    assert!(framed_rect(&fb, WEATHER_BUTTON).is_some(), "weather frame");
    assert!(framed_rect(&fb, QUOTE_CHIP).is_none(), "quote no frame");
}

#[test]
fn chips_do_not_overlap_month_title_wifi_or_battery() {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Some(NOW), LowerWidgetView::Quote);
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
        alloc::vec![QUOTE_CHIP, WEATHER_BUTTON, after.lower, after.list]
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
        StatusBarView::Weather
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

/// Inactive chips must clear their rectangle first (issue 229). A dark fill left from the
/// active state must not stay under the black glyph.
#[test]
fn inactive_chip_clears_dark_fill_before_glyph() {
    let mut on_white = FrameBuffer::new_boxed();
    draw(&mut on_white, Some(NOW), LowerWidgetView::Clothes);

    let mut on_dark = FrameBuffer::new_boxed();
    let _ = on_dark.fill_solid(&QUOTE_CHIP.rectangle(), Gray4::BLACK);
    let _ = on_dark.fill_solid(&WEATHER_BUTTON.rectangle(), Gray4::BLACK);
    draw(&mut on_dark, Some(NOW), LowerWidgetView::Clothes);

    assert_eq!(
        chip_pixels(&on_dark, QUOTE_CHIP),
        chip_pixels(&on_white, QUOTE_CHIP),
        "inactive quote chip must clear its rectangle"
    );

    let mut quote_on_white = FrameBuffer::new_boxed();
    draw(&mut quote_on_white, Some(NOW), LowerWidgetView::Quote);
    let mut quote_on_dark = FrameBuffer::new_boxed();
    let _ = quote_on_dark.fill_solid(&WEATHER_BUTTON.rectangle(), Gray4::BLACK);
    draw(&mut quote_on_dark, Some(NOW), LowerWidgetView::Quote);
    assert_eq!(
        chip_pixels(&quote_on_dark, WEATHER_BUTTON),
        chip_pixels(&quote_on_white, WEATHER_BUTTON),
        "inactive weather chip must clear its rectangle"
    );
}
