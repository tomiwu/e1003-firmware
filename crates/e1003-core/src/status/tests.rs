use alloc::boxed::Box;

use embedded_graphics_core::pixelcolor::Gray4;

use super::*;
use crate::framebuffer::{FrameBuffer, WIDTH};
use crate::icons::Icon;
use crate::layout::{QUOTE_CHIP, Rect, WEATHER_BUTTON};
use crate::text;

#[test]
fn battery_curve_table() {
    let table = [
        (0, None),
        (1, Some(0)),
        (3000, Some(0)),
        (3300, Some(0)),
        (3305, Some(1)),
        (3480, Some(20)),
        (3750, Some(50)),
        (4020, Some(80)),
        (4200, Some(100)),
        (4400, Some(100)),
    ];
    for (mv, percent) in table {
        assert_eq!(battery_percent(mv), percent, "{mv} mV");
    }
}

#[test]
fn wifi_bars_from_rssi() {
    let table = [
        (-30, 4),
        (-55, 4),
        (-56, 3),
        (-67, 3),
        (-68, 2),
        (-75, 2),
        (-76, 1),
        (-85, 1),
        (-86, 0),
        (i8::MIN, 0),
    ];
    for (rssi, bars) in table {
        assert_eq!(wifi_bars(rssi), bars, "{rssi} dBm");
    }
}

#[test]
fn icons_show_only_when_active() {
    assert_eq!(status_icons(StatusInput::default()), StatusIcons::default());
    let all = StatusInput {
        offline: true,
        data_age_s: Some(STALE_AFTER_S + 1),
        battery: Some(19),
    };
    assert_eq!(
        status_icons(all),
        StatusIcons {
            offline: true,
            stale: true,
            low_battery: true
        }
    );
    let edge = StatusInput {
        offline: false,
        data_age_s: Some(STALE_AFTER_S),
        battery: Some(20),
    };
    assert_eq!(
        status_icons(edge),
        StatusIcons::default(),
        "24 h and 20 % are not yet"
    );
}

fn state() -> AppState {
    AppState {
        month: Month {
            year: 2026,
            month: 11,
        },
        today: Date {
            year: 2026,
            month: 11,
            day: 10,
        },
        selected: Date {
            year: 2026,
            month: 11,
            day: 10,
        },
        data_hash: fnv1a(b"{\"v\":1}"),
        icons: StatusIcons::default(),
        battery: Some(80),
    }
}

#[test]
fn hash_changes_on_each_field_except_battery() {
    let base = state_hash(&state());
    let changed = [
        AppState {
            month: Month {
                year: 2026,
                month: 12,
            },
            ..state()
        },
        AppState {
            month: Month {
                year: 2027,
                month: 11,
            },
            ..state()
        },
        AppState {
            today: Date {
                day: 11,
                ..state().today
            },
            ..state()
        },
        AppState {
            selected: Date {
                day: 3,
                ..state().selected
            },
            ..state()
        },
        AppState {
            data_hash: fnv1a(b"{\"v\":2}"),
            ..state()
        },
        AppState {
            icons: StatusIcons {
                offline: true,
                ..StatusIcons::default()
            },
            ..state()
        },
        AppState {
            icons: StatusIcons {
                stale: true,
                ..StatusIcons::default()
            },
            ..state()
        },
    ];
    for s in changed {
        assert_ne!(state_hash(&s), base, "{s:?}");
    }
    let battery = AppState {
        battery: Some(5),
        icons: StatusIcons {
            low_battery: true,
            ..StatusIcons::default()
        },
        ..state()
    };
    assert_eq!(state_hash(&battery), base);
    assert_eq!(
        state_hash(&AppState {
            battery: None,
            ..state()
        }),
        base
    );
}

#[test]
fn fnv1a_matches_the_reference_values() {
    assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    assert_eq!(fnv1a_from(fnv1a(b"foo"), b"bar"), fnv1a(b"foobar"));
}

#[test]
fn status_icons_fill_slots_from_the_right() {
    let step = i32::from(ICON_SIZE) + ICON_GAP;
    assert_eq!(icon_x(0), ICON_RIGHT - i32::from(ICON_SIZE));
    assert_eq!(icon_x(1), ICON_RIGHT - i32::from(ICON_SIZE) - step);
    let mut fb = FrameBuffer::new_boxed();
    let only_stale = StatusIcons {
        stale: true,
        ..StatusIcons::default()
    };
    draw_status(&mut fb, only_stale, None);
    let dark = |x0: i32| {
        let y0 = ICON_TOP;
        let y1 = ICON_TOP + i32::from(ICON_SIZE);
        (x0..x0 + i32::from(ICON_SIZE)).any(|x| {
            (y0..y1).any(|y| {
                fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap()) == Some(Gray4::BLACK)
            })
        })
    };
    assert!(dark(icon_x(0)), "stale takes slot 0 when online");
    assert!(!dark(icon_x(1)));
    assert!(!dark(BATTERY_X), "unknown battery is not drawn");
}

#[test]
fn battery_is_drawn_when_known() {
    let mut fb = FrameBuffer::new_boxed();
    draw_status(&mut fb, StatusIcons::default(), Some(50));
    let y = u16::try_from(BATTERY_TOP + i32::from(BATTERY_BODY_H) / 2).unwrap();
    assert_eq!(
        fb.pixel(u16::try_from(BATTERY_X + 1).unwrap(), y),
        Some(Gray4::BLACK),
        "battery body line"
    );
    assert_eq!(
        fb.pixel(u16::try_from(icon_x(0) - 8).unwrap(), y),
        Some(Gray4::WHITE),
        "no status icons"
    );
}

#[test]
fn status_icon_boxes_meet_the_size_and_margin_rules() {
    const {
        assert!(ICON_SIZE >= 56);
        assert!(BATTERY_BODY_W >= 64 && BATTERY_BODY_H >= 32);
        assert!(ICON_TOP >= PANEL_MARGIN);
        assert!(BATTERY_TOP >= PANEL_MARGIN);
        assert!(ICON_RIGHT <= QUOTE_CHIP.x - PANEL_MARGIN);
        assert!(BATTERY_X + BATTERY_ICON_W as i32 <= WIDTH as i32 - PANEL_MARGIN);
    }
    assert!(text::px(BATTERY_PERCENT_FONT) >= 32);
}

#[test]
fn status_boxes_do_not_overlap_the_view_chips() {
    let weather = WEATHER_BUTTON;
    let quote = QUOTE_CHIP;
    let status = |slot| {
        Rect::new(
            icon_x(slot),
            ICON_TOP,
            i32::from(ICON_SIZE),
            i32::from(ICON_SIZE),
        )
    };
    let battery = Rect::new(
        BATTERY_X,
        BATTERY_TOP,
        i32::from(BATTERY_ICON_W),
        i32::from(BATTERY_ICON_H),
    );
    let label_w = i32::try_from(text::measure(BATTERY_PERCENT_FONT, "100")).unwrap();
    let percent = Rect::new(
        BATTERY_X - BATTERY_TEXT_GAP - label_w,
        BATTERY_TOP,
        label_w,
        i32::from(BATTERY_ICON_H).max(i32::from(text::px(BATTERY_PERCENT_FONT))),
    );
    for box_ in [status(0), status(1), battery, percent] {
        assert!(box_.x >= PANEL_MARGIN, "left margin {box_:?}");
        assert!(
            box_.x + box_.w <= i32::from(WIDTH) - PANEL_MARGIN,
            "right margin {box_:?}"
        );
        assert!(box_.y >= PANEL_MARGIN, "top margin {box_:?}");
        assert!(
            !rects_overlap(box_, weather),
            "overlap {box_:?} and weather {weather:?}"
        );
        assert!(
            !rects_overlap(box_, quote),
            "overlap {box_:?} and quote {quote:?}"
        );
    }
    assert!(!rects_overlap(quote, weather), "quote and weather");
    assert!(!rects_overlap(battery, percent), "battery and percent");
    assert!(!rects_overlap(status(0), battery), "status and battery");
}

#[test]
fn offline_icon_uses_only_black_ink_with_thick_strokes() {
    let mut fb = FrameBuffer::new_boxed();
    let icons = StatusIcons {
        offline: true,
        ..StatusIcons::default()
    };
    draw_status(&mut fb, icons, None);
    let x0 = icon_x(0);
    let muted = crate::icons::Style::NORMAL.muted;
    let mut black = 0usize;
    for y in ICON_TOP..ICON_TOP + i32::from(ICON_SIZE) {
        for x in x0..x0 + i32::from(ICON_SIZE) {
            let p = fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
            assert_ne!(p, Some(muted), "muted pixel at {x},{y}");
            if p == Some(Gray4::BLACK) {
                black += 1;
            }
        }
    }
    assert!(black > 200, "offline icon ink {black}");
    assert!(
        max_black_run_near_slash(&fb, x0) >= 4,
        "offline slash stroke"
    );
}

#[test]
fn battery_percent_text_is_drawn_next_to_the_icon() {
    for percent in [15u8, 80] {
        let mut fb = FrameBuffer::new_boxed();
        draw_status(&mut fb, StatusIcons::default(), Some(percent));
        let label = format!("{percent}");
        let w = i32::try_from(text::measure(BATTERY_PERCENT_FONT, &label)).unwrap();
        let text_x = BATTERY_X - BATTERY_TEXT_GAP - w;
        let baseline = text::centre_baseline(
            BATTERY_PERCENT_FONT,
            BATTERY_TOP + i32::from(BATTERY_ICON_H) / 2,
        );
        let ink = (0..w)
            .filter(|dx| {
                let x = text_x + dx;
                let y = baseline - 10;
                (y..y + 20).any(|yy| {
                    fb.pixel(u16::try_from(x).unwrap(), u16::try_from(yy).unwrap())
                        == Some(Gray4::BLACK)
                })
            })
            .count();
        assert!(ink > 20, "{percent}% label ink {ink}");
        let fill_x = BATTERY_X + 8;
        let fill_y = BATTERY_TOP + i32::from(BATTERY_BODY_H) / 2;
        assert_eq!(
            fb.pixel(
                u16::try_from(fill_x).unwrap(),
                u16::try_from(fill_y).unwrap()
            ),
            Some(Gray4::BLACK),
            "{percent}% fill"
        );
    }
}

#[test]
fn is_low_battery_is_strictly_below_threshold() {
    assert!(is_low_battery(0));
    assert!(is_low_battery(LOW_BATTERY_PERCENT - 1));
    assert!(!is_low_battery(LOW_BATTERY_PERCENT));
    assert!(!is_low_battery(100));
}

#[test]
fn low_battery_draws_warning_mark_normal_charge_does_not() {
    let mark = |percent: u8| {
        let mut fb = FrameBuffer::new_boxed();
        let icons = status_icons(StatusInput {
            battery: Some(percent),
            ..StatusInput::default()
        });
        draw_status(&mut fb, icons, Some(percent));
        // "!" stem and the gap below it, at the body centre (native 72 x 32 grid).
        let x = u16::try_from(BATTERY_X + 32).unwrap();
        let stem = fb.pixel(x, u16::try_from(BATTERY_TOP + 10).unwrap());
        let gap = fb.pixel(x, u16::try_from(BATTERY_TOP + 20).unwrap());
        (stem, gap)
    };
    assert_eq!(
        mark(15),
        (Some(Gray4::BLACK), Some(Gray4::WHITE)),
        "15 %: black warning stem and white gap"
    );
    assert_eq!(
        mark(80),
        (Some(Gray4::BLACK), Some(Gray4::BLACK)),
        "80 %: solid fill, no warning gap"
    );
}

#[test]
fn battery_icon_maps_low_flag() {
    assert_eq!(
        battery_icon(15, true),
        Icon::Battery {
            percent: 15,
            low: true
        }
    );
    assert_eq!(
        battery_icon(80, false),
        Icon::Battery {
            percent: 80,
            low: false
        }
    );
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn max_black_run_near_slash(fb: &FrameBuffer<Box<[u8]>>, icon_left: i32) -> i32 {
    let mut best = 0i32;
    let y0 = ICON_TOP + i32::from(ICON_SIZE) / 4;
    let y1 = ICON_TOP + 3 * i32::from(ICON_SIZE) / 4;
    for y in y0..y1 {
        let mut run = 0i32;
        for x in icon_left..icon_left + i32::from(ICON_SIZE) {
            let black = fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap())
                == Some(Gray4::BLACK);
            if black {
                run += 1;
                best = best.max(run);
            } else {
                run = 0;
            }
        }
    }
    best
}

#[test]
fn pin_reading_is_doubled_to_the_cell_voltage() {
    assert_eq!(battery_percent_from_pin(0), None);
    assert_eq!(battery_percent_from_pin(1650), Some(0));
    assert_eq!(battery_percent_from_pin(2100), Some(100));
    assert_eq!(battery_percent_from_pin(1875), Some(50));
    assert_eq!(battery_percent_from_pin(u16::MAX), Some(100));
}

#[test]
fn zero_percent_only_below_empty_pin_threshold() {
    assert_eq!(battery_percent_from_pin(50), None, "noise before ADC ready");
    assert_eq!(battery_percent_from_pin(MIN_PIN_MV - 1), None);
    assert_eq!(battery_percent_from_pin(EMPTY_PIN_MV - 1), Some(0));
    assert_eq!(battery_percent_from_pin(EMPTY_PIN_MV), Some(0));
}

#[test]
fn charged_pin_near_ninety_one_percent() {
    assert_eq!(battery_percent_from_pin(2059), Some(91));
}

#[test]
fn median_of_eight_pin_samples() {
    let samples = [100, 50, 200, 150, 180, 120, 160, 140];
    assert_eq!(median_pin_mv(samples), 145);
    let same = [1900u16; BATTERY_SAMPLE_COUNT];
    assert_eq!(median_pin_mv(same), 1900);
}

#[test]
fn battery_mv_below_two_five_thousand_is_unknown() {
    assert_eq!(battery_percent_from_pin(1249), None, "2498 mV cell");
    assert_eq!(battery_percent_from_pin(50), None, "noise");
    assert_eq!(
        battery_percent_from_pin(1250),
        Some(0),
        "2500 mV clamps to empty"
    );
}

#[test]
fn median_then_percent_at_empty_and_full_cell() {
    let empty_pin = [1650u16; BATTERY_SAMPLE_COUNT];
    assert_eq!(
        battery_percent_from_pin(median_pin_mv(empty_pin)),
        Some(0),
        "3300 mV"
    );
    let full_pin = [2100u16; BATTERY_SAMPLE_COUNT];
    assert_eq!(
        battery_percent_from_pin(median_pin_mv(full_pin)),
        Some(100),
        "4200 mV"
    );
}
