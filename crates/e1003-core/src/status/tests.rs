use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::*;
use crate::framebuffer::FrameBuffer;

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
    assert_eq!(icon_x(0), 1588 - 32);
    assert_eq!(icon_x(1), 1588 - 32 - 40);
    let mut fb = FrameBuffer::new_boxed();
    let only_stale = StatusIcons {
        stale: true,
        ..StatusIcons::default()
    };
    draw_status(&mut fb, only_stale, None).unwrap();
    let dark = |x0: i32| {
        (x0..x0 + 32)
            .any(|x| (12..44).any(|y| fb.pixel(u16::try_from(x).unwrap(), y) == Some(Gray4::BLACK)))
    };
    assert!(dark(icon_x(0)), "stale takes slot 0 when online");
    assert!(!dark(icon_x(1)));
    assert!(!dark(BATTERY_X), "unknown battery is not drawn");
}

#[test]
fn battery_is_drawn_when_known() {
    let mut fb = FrameBuffer::new_boxed();
    draw_status(&mut fb, StatusIcons::default(), Some(50)).unwrap();
    assert_eq!(fb.pixel(1829, 30), Some(Gray4::BLACK), "battery body line");
    assert_eq!(fb.pixel(1500, 30), Some(Gray4::WHITE), "no status icons");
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
