//! Tests of the meteogram: parser, scales, drawing and the inside-the-slot property.
//! Invented data only.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use proptest::prelude::*;

use super::scale::{LINE_PAD, PAD, PLOT_H};
use super::*;
use crate::contract::{self, MAX_HOURLY, Time};
use crate::framebuffer::{self, FrameBuffer};
use crate::slot::SLOT;

const HEAD: &str = r#""month": "2031-02", "events": []"#;

fn parse_hourly(items: &str) -> (Vec<HourlyEntry>, u8) {
    let json = format!(r#"{{{HEAD}, "weather": {{"hourly": {items}}}}}"#);
    let data = contract::parse(json.as_bytes()).unwrap();
    (data.weather_hourly, data.widget_warnings)
}

fn hourly_len(json: &str) -> usize {
    contract::parse(json.as_bytes())
        .unwrap()
        .weather_hourly
        .len()
}

fn item(time: &str, temp: &str, precip: &str) -> String {
    format!(r#"{{"time": "{time}", "temp": {temp}, "precip": {precip}, "icon": 61}}"#)
}

fn entry(hour: u8, temp_tenths: i16, precip_hundredths: u16) -> HourlyEntry {
    HourlyEntry {
        time: Time { hour, minute: 0 },
        temp_tenths,
        precip_hundredths,
        code: 3,
        cloud_percent: None,
    }
}

fn day(temp: impl Fn(u8) -> i16, precip: impl Fn(u8) -> u16) -> Vec<HourlyEntry> {
    (0..24).map(|h| entry(h, temp(h), precip(h))).collect()
}

#[test]
fn parser_reads_present_list() {
    let items = format!(
        "[{}, {}]",
        item("06:00", "-1.25", "0.5"),
        item("07:00", "3", "0")
    );
    let (hours, warnings) = parse_hourly(&items);
    assert_eq!(warnings, 0);
    assert_eq!(hours.len(), 2);
    assert_eq!(hours[0].time, Time { hour: 6, minute: 0 });
    assert_eq!(hours[0].temp_tenths, -13);
    assert_eq!(hours[0].precip_hundredths, 50);
    assert_eq!(hours[0].code, 61);
    assert_eq!(hours[1].temp_tenths, 30);
}

#[test]
fn parser_missing_or_wrong_shape_is_empty() {
    let json = format!("{{{HEAD}}}");
    assert_eq!(hourly_len(&json), 0);
    let json = format!(r#"{{{HEAD}, "weather": {{"now": {{"temp": 1, "icon": 0}}}}}}"#);
    assert_eq!(hourly_len(&json), 0);
    assert_eq!(parse_hourly("{}").0.len(), 0);
    assert_eq!(parse_hourly("[]").0.len(), 0);
}

#[test]
fn parser_keeps_at_most_48_entries() {
    let all: Vec<String> = (0..60)
        .map(|i| item(&format!("{:02}:00", i % 24), "1", "0"))
        .collect();
    let (hours, _) = parse_hourly(&format!("[{}]", all.join(",")));
    assert_eq!(hours.len(), MAX_HOURLY);
}

#[test]
fn parser_skips_bad_entries() {
    let items = [
        item("06:00", "1", "0"),
        item("25:00", "1", "0"),
        item("6:00", "1", "0"),
        item("07:00", "150", "0"),
        item("08:00", "1", "-1"),
        item("09:00", "1", "500"),
        String::from(r#"{"time": "10:00"}"#),
        String::from("42"),
        item("11:30", "2", "0.01"),
    ];
    let (hours, warnings) = parse_hourly(&format!("[{}]", items.join(",")));
    assert_eq!(warnings, 0);
    let times: Vec<Time> = hours.iter().map(|h| h.time).collect();
    assert_eq!(
        times,
        [
            Time { hour: 6, minute: 0 },
            Time {
                hour: 11,
                minute: 30
            }
        ]
    );
    assert_eq!(hours[1].precip_hundredths, 1);
}

#[test]
fn bad_weather_block_gives_warning_and_no_hours() {
    let json = format!(r#"{{{HEAD}, "weather": 5}}"#);
    let data = contract::parse(json.as_bytes()).unwrap();
    assert_eq!(data.weather_hourly.len(), 0);
    assert_eq!(data.widget_warnings, 1);
}

#[test]
fn scale_min_equal_to_max() {
    let hours = [entry(0, 50, 0), entry(1, 50, 0)];
    assert_eq!(temp_range(&hours), (40, 60));
    let range = temp_range(&hours);
    let y = temp_y(50, range, PLOT);
    assert!(y > PLOT.y && y < PLOT.y + PLOT_H);
    assert_eq!(temp_range(&[]), (-10, 10));
}

#[test]
fn scale_negative_values() {
    let hours = [entry(0, -80, 0), entry(1, -20, 0)];
    let range = temp_range(&hours);
    assert_eq!(range, (-80, -20));
    assert_eq!(temp_y(-80, range, PLOT), PLOT.y + PLOT_H - LINE_PAD);
    assert_eq!(temp_y(-20, range, PLOT), PLOT.y + LINE_PAD);
    assert_eq!(whole_degrees(-25), -3);
    assert_eq!(whole_degrees(-24), -2);
    assert_eq!(whole_degrees(25), 3);
    assert_eq!(whole_degrees(0), 0);
}

#[test]
fn scale_zero_precipitation() {
    let hours = day(|_| 100, |_| 0);
    assert_eq!(precip_full(&hours), scale::PRECIP_FULL);
    assert_eq!(bar_height(0, scale::PRECIP_FULL, PLOT), 0);
    assert!(bar_rect(0, hours.len(), &hours[0], scale::PRECIP_FULL, PLOT).is_none());
}

#[test]
fn scale_precipitation_bars() {
    assert_eq!(bar_height(200, 200, PLOT), PLOT_H - PAD);
    assert_eq!(bar_height(100, 200, PLOT), (PLOT_H - PAD) / 2);
    assert_eq!(bar_height(500, 200, PLOT), PLOT_H - PAD);
    let hours = [entry(0, 0, 100), entry(1, 0, 900)];
    assert_eq!(precip_full(&hours), 900);
    let r = bar_rect(1, 2, &hours[1], 900, PLOT).unwrap();
    assert_eq!(r.y, PLOT.y + PLOT_H - (PLOT_H - PAD));
}

#[test]
fn cells_and_columns() {
    assert_eq!(cell_width(1, PLOT), scale::MAX_CELL);
    assert_eq!(cell_width(24, PLOT), scale::MAX_CELL);
    assert_eq!(cell_width(48, PLOT), PLOT.w / 48);
    assert_eq!(cell_width(0, PLOT), scale::MAX_CELL);
    assert_eq!(centre_x(0, 24, PLOT), PLOT.x + 20);
    assert_eq!(centre_x(1, 24, PLOT) - centre_x(0, 24, PLOT), 40);
}

#[test]
fn drawing_an_empty_list_changes_nothing() {
    let blank = FrameBuffer::new_boxed();
    let mut fb = FrameBuffer::new_boxed();
    draw_meteogram(&mut fb, &[], SLOT);
    assert_eq!(framebuffer::damage(&blank, &fb).len(), 0);
}

#[test]
fn drawing_uses_black_line_and_grey_bars() {
    let hours = day(|h| i16::from(h) * 5, |_| 150);
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.fill_solid(&SLOT.rectangle(), Gray4::WHITE);
    let plot = plot_in(SLOT);
    draw_meteogram(&mut fb, &hours, SLOT);
    let pts = line_points(&hours, plot);
    let at = |x: i32, y: i32| fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
    assert!(
        pts.iter().any(|p| at(p.x, p.y) == Some(Gray4::BLACK)),
        "temperature line"
    );
    let bar = bar_rect(5, hours.len(), &hours[5], precip_full(&hours), plot).unwrap();
    assert_eq!(at(bar.x + 1, bar.y + 10), Some(bar_colour()));
}

fn inside_lower(r: Rect) -> bool {
    let lower = crate::layout::right_column_layout(0, false).lower;
    r.x >= lower.x
        && r.y >= lower.y
        && r.x + r.w <= lower.x + lower.w
        && r.y + r.h <= lower.y + lower.h
}

fn arb_entry() -> impl Strategy<Value = HourlyEntry> {
    (0u8..24, -999i16..=999, 0u16..=9999, any::<u8>()).prop_map(|(hour, t, p, code)| HourlyEntry {
        time: Time { hour, minute: 0 },
        temp_tenths: t,
        precip_hundredths: p,
        code,
        cloud_percent: None,
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn every_point_is_inside_the_slot(hours in proptest::collection::vec(arb_entry(), 1..=48)) {
        for p in line_points(&hours, PLOT) {
            let lower = crate::layout::right_column_layout(0, false).lower;
            prop_assert!(lower.contains(p.x - 3, p.y - 3) && lower.contains(p.x + 3, p.y + 3));
        }
        let full = precip_full(&hours);
        for (i, h) in hours.iter().enumerate() {
            if let Some(r) = bar_rect(i, hours.len(), h, full, PLOT) {
                prop_assert!(inside_lower(r));
            }
        }
        let blank = FrameBuffer::new_boxed();
        let mut fb = FrameBuffer::new_boxed();
        draw_meteogram(&mut fb, &hours, SLOT);
        let lower = crate::layout::right_column_layout(0, false).lower;
        let slot = framebuffer::Area {
            x: u16::try_from(lower.x).unwrap_or(0),
            y: u16::try_from(lower.y).unwrap_or(0),
            w: u16::try_from(lower.w).unwrap_or(0),
            h: u16::try_from(lower.h).unwrap_or(0),
        };
        for a in framebuffer::damage(&blank, &fb) {
            prop_assert!(a.x >= slot.x && a.y >= slot.y);
            prop_assert!(usize::from(a.x) + usize::from(a.w) <= usize::from(slot.x + slot.w));
            prop_assert!(usize::from(a.y) + usize::from(a.h) <= usize::from(slot.y + slot.h));
        }
    }
}
