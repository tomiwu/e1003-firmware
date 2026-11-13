//! Tests of the readable meteogram (issue 218): `HH:00` hour labels from the first hour,
//! larger weather icons, and min and max labels at their hours that never touch the line,
//! the bars or the baseline. Invented data only.

use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use proptest::prelude::*;

use super::*;
use crate::contract::Time;
use crate::framebuffer::FrameBuffer;
use crate::slot::SLOT;

fn entry(hour: u8, temp_tenths: i16, precip_hundredths: u16) -> HourlyEntry {
    HourlyEntry {
        time: Time { hour, minute: 0 },
        temp_tenths,
        precip_hundredths,
        code: 3,
        cloud_percent: None,
    }
}

/// 24 entries from `start`, the temperature and the rain picked by the entry index.
fn from_hour(start: u8, temp: impl Fn(u8) -> i16, precip: impl Fn(u8) -> u16) -> Vec<HourlyEntry> {
    (0..24u8)
        .map(|i| entry((start + i) % 24, temp(i), precip(i)))
        .collect()
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// The line, the bars and the baseline, made from the drawing primitives.
fn chart_boxes(hours: &[HourlyEntry], plot: Rect) -> Vec<Rect> {
    let mut boxes = line_rects(&line_points(hours, plot));
    let full = precip_full(hours);
    boxes.extend(
        hours
            .iter()
            .enumerate()
            .filter_map(|(i, h)| bar_rect(i, hours.len(), h, full, plot)),
    );
    boxes.push(baseline_rect(plot));
    boxes
}

fn touches_chart(label: Rect, hours: &[HourlyEntry], plot: Rect) -> bool {
    let near = Rect::new(label.x - 1, label.y - 1, label.w + 2, label.h + 2);
    chart_boxes(hours, plot)
        .into_iter()
        .any(|b| overlaps(near, b))
}

fn texts(labels: &[Label]) -> Vec<&str> {
    labels.iter().map(|l| l.text.as_str()).collect()
}

#[test]
fn hour_labels_have_the_form_hh_00() {
    let hours = from_hour(13, |_| 50, |_| 0);
    let labels = hour_labels(&hours, plot_in(SLOT));
    assert_eq!(texts(&labels), ["13:00", "19:00", "01:00", "07:00"]);
    for l in &labels {
        let b = l.text.as_bytes();
        assert_eq!(b.len(), 5, "{}", l.text);
        assert!(b[0].is_ascii_digit() && b[1].is_ascii_digit() && &b[2..] == b":00");
    }
}

#[test]
fn first_hour_has_a_label_when_it_is_not_a_multiple_of_6() {
    let hours = from_hour(21, |_| 50, |_| 0);
    let plot = plot_in(SLOT);
    let labels = hour_labels(&hours, plot);
    assert_eq!(texts(&labels), ["21:00", "03:00", "09:00", "15:00"]);
    let first = labels[0].rect;
    let x = centre_x(0, hours.len(), plot);
    assert!(
        first.x <= x && x < first.x + first.w,
        "start label is at the start"
    );
}

#[test]
fn hour_labels_do_not_overlap_and_stay_in_the_slot_for_48_entries() {
    let hours: Vec<HourlyEntry> = (0..48u8).map(|i| entry(i % 24, 10, 0)).collect();
    let plot = plot_in(SLOT);
    let labels = hour_labels(&hours, plot);
    assert_eq!(texts(&labels), ["00:00", "12:00", "00:00", "12:00"]);
    for pair in labels.windows(2) {
        assert!(pair[0].rect.x + pair[0].rect.w + HOUR_GAP <= pair[1].rect.x);
    }
    for l in &labels {
        assert!(l.rect.x >= SLOT.x && l.rect.x + l.rect.w <= SLOT.x + SLOT.w);
    }
}

#[test]
fn weather_icons_are_larger_than_48_px_and_do_not_overlap() {
    assert_eq!(ICON, 64, "larger than the 48 px icons before issue 218");
    let plot = plot_in(SLOT);
    for count in [1, 12, 24, 36, 48] {
        let step = icon_step(count, plot);
        assert!(step >= scale::ICON_STEP);
        let gap = centre_x(step, count, plot) - centre_x(0, count, plot);
        assert!(gap >= i32::from(ICON) + 8, "count {count}: gap {gap}");
    }
    assert!(
        plot.y >= SLOT.y + ICON_TOP + i32::from(ICON),
        "icons are above the plot"
    );
}

#[test]
fn min_and_max_labels_are_at_their_hours() {
    let hours = from_hour(
        0,
        |i| [30, 10, 20, 60, 50, 40][usize::from(i % 6)] + i16::from(i),
        |_| 0,
    );
    let plot = plot_in(SLOT);
    let labels = minmax_labels(&hours, plot);
    assert_eq!(texts(&labels), ["8°", "1°"]);
    let max_x = centre_x(21, hours.len(), plot);
    let min_x = centre_x(1, hours.len(), plot);
    let [max, min] = [labels[0].rect, labels[1].rect];
    assert!(
        max.x <= max_x && max_x < max.x + max.w,
        "max above its hour"
    );
    assert!(
        min.x <= min_x && min_x < min.x + min.w,
        "min below its hour"
    );
    let max_y = temp_y(81, temp_range(&hours), plot);
    let min_y = temp_y(11, temp_range(&hours), plot);
    assert!(max.y + max.h < max_y, "max label is above the max point");
    assert!(min.y > min_y, "min label is below the min point");
}

#[test]
fn min_and_max_labels_at_the_plot_edges_do_not_touch_the_chart() {
    let plot = plot_in(SLOT);
    let falling = from_hour(21, |i| 120 - i16::from(i) * 10, |i| u16::from(i) * 20);
    let rising = from_hour(21, |i| i16::from(i) * 10 - 120, |i| 480 - u16::from(i) * 20);
    let wet = from_hour(21, |i| i16::from(i % 2) * 300, |_| 900);
    for hours in [falling, rising, wet] {
        let labels = minmax_labels(&hours, plot);
        assert_eq!(labels.len(), 2);
        for l in &labels {
            assert!(
                !touches_chart(l.rect, &hours, plot),
                "{} at {:?}",
                l.text,
                l.rect
            );
        }
        assert!(!overlaps(labels[0].rect, labels[1].rect));
    }
}

#[test]
fn flat_series_has_one_label() {
    let hours = from_hour(21, |_| 42, |_| 0);
    let labels = minmax_labels(&hours, plot_in(SLOT));
    assert_eq!(texts(&labels), ["4°"]);
    assert_eq!(minmax_labels(&[], plot_in(SLOT)).len(), 0);
}

#[test]
fn label_pixels_stay_in_their_boxes() {
    let hours = from_hour(21, |i| i16::from(i) * 10 - 125, |_| 0);
    let plot = plot_in(SLOT);
    let mut labels = minmax_labels(&hours, plot);
    labels.extend(hour_labels(&hours, plot));
    for l in labels {
        let mut fb = FrameBuffer::new_boxed();
        let _ = fb.fill_solid(&SLOT.rectangle(), Gray4::WHITE);
        draw_label(&mut fb, &l, label_font(&l));
        for y in SLOT.y..SLOT.y + SLOT.h {
            for x in SLOT.x..SLOT.x + SLOT.w {
                let p = fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
                if p != Some(Gray4::WHITE) {
                    assert!(
                        l.rect.contains(x, y),
                        "{} pixel ({x},{y}) out of {:?}",
                        l.text,
                        l.rect
                    );
                }
            }
        }
    }
}

fn label_font(l: &Label) -> text::FontId {
    if l.text.contains(':') {
        text::FontId::ChartHour
    } else {
        text::FontId::ChartMinmax
    }
}

fn arb_entry() -> impl Strategy<Value = HourlyEntry> {
    (0u8..24, -999i16..=999, 0u16..=9999).prop_map(|(hour, t, p)| entry(hour, t, p))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn min_and_max_labels_never_touch_the_chart(
        hours in proptest::collection::vec(arb_entry(), 1..=48)
    ) {
        let plot = plot_in(SLOT);
        let labels = minmax_labels(&hours, plot);
        for l in &labels {
            prop_assert!(!touches_chart(l.rect, &hours, plot), "{} at {:?}", l.text, l.rect);
            prop_assert!(l.rect.x >= SLOT.x && l.rect.x + l.rect.w <= SLOT.x + SLOT.w);
            prop_assert!(l.rect.y >= SLOT.y + ICON_TOP + i32::from(ICON));
            prop_assert!(l.rect.y + l.rect.h <= plot.y + plot.h);
        }
        if let [a, b] = labels.as_slice() {
            prop_assert!(!overlaps(a.rect, b.rect));
        }
    }
}

#[test]
fn hour_font_has_the_colon() {
    assert!(text::has_glyph(text::FontId::ChartHour, ':'));
    assert_eq!(hour_text(Time { hour: 7, minute: 0 }), "07:00");
}
