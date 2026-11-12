//! Tests of the weather now. Invented data only.

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::*;
use crate::contract;
use crate::layout as l;

fn now_of(json: &str) -> (Option<WeatherNow>, u8) {
    let data = contract::parse(json.as_bytes()).unwrap();
    (data.weather_now, data.widget_warnings)
}

const HEAD: &str = r#""month": "2031-02", "events": []"#;

#[test]
fn parser_reads_weather_now() {
    let (now, warnings) = now_of(&format!(
        r#"{{{HEAD}, "weather": {{"now": {{"temp": 21.4, "icon": 2}}}}}}"#
    ));
    assert_eq!(
        now,
        Some(WeatherNow {
            code: 2,
            temp_c: 21,
            wind_kmh: None,
        })
    );
    assert_eq!(warnings, 0);
}

#[test]
fn parser_without_weather_or_now() {
    assert_eq!(now_of(&format!("{{{HEAD}}}")), (None, 0));
    assert_eq!(
        now_of(&format!(r#"{{{HEAD}, "weather": {{"hourly": {{}}}}}}"#)),
        (None, 0)
    );
}

#[test]
fn parser_negative_and_rounding() {
    let t = |temp: &str| {
        now_of(&format!(
            r#"{{{HEAD}, "weather": {{"now": {{"temp": {temp}, "icon": 0}}}}}}"#
        ))
        .0
    };
    assert_eq!(
        t("-3.5"),
        Some(WeatherNow {
            code: 0,
            temp_c: -4,
            wind_kmh: None,
        })
    );
    assert_eq!(
        t("-3.4"),
        Some(WeatherNow {
            code: 0,
            temp_c: -3,
            wind_kmh: None,
        })
    );
    assert_eq!(
        t("-0.4"),
        Some(WeatherNow {
            code: 0,
            temp_c: 0,
            wind_kmh: None,
        })
    );
    assert_eq!(
        t("2.5"),
        Some(WeatherNow {
            code: 0,
            temp_c: 3,
            wind_kmh: None,
        })
    );
    assert_eq!(
        t("99.4"),
        Some(WeatherNow {
            code: 0,
            temp_c: 99,
            wind_kmh: None,
        })
    );
}

#[test]
fn parser_bad_weather_is_a_warning_not_an_error() {
    for bad in [
        r#""now": {"temp": "warm", "icon": 1}"#,
        r#""now": {"temp": 1, "icon": 300}"#,
        r#""now": {"temp": 120, "icon": 1}"#,
    ] {
        let (now, warnings) = now_of(&format!(r#"{{{HEAD}, "weather": {{{bad}}}}}"#));
        assert_eq!((now, warnings), (None, 1), "{bad}");
    }
}

#[test]
fn unknown_code_is_a_cloud() {
    assert_eq!(icon_kind(3), WeatherKind::Cloudy);
    assert_eq!(icon_kind(4), WeatherKind::Cloudy);
    assert_eq!(icon_kind(100), WeatherKind::Cloudy);
    assert_eq!(icon_kind(255), WeatherKind::Cloudy);
}

#[test]
fn each_code_group_has_its_picture() {
    let cases = [
        (0, WeatherKind::Clear),
        (1, WeatherKind::Clear),
        (2, WeatherKind::PartlyCloudy),
        (45, WeatherKind::Fog),
        (48, WeatherKind::Fog),
        (51, WeatherKind::Rain),
        (67, WeatherKind::Rain),
        (71, WeatherKind::Snow),
        (77, WeatherKind::Snow),
        (80, WeatherKind::Rain),
        (82, WeatherKind::Rain),
        (85, WeatherKind::Snow),
        (86, WeatherKind::Snow),
        (95, WeatherKind::Thunder),
        (99, WeatherKind::Thunder),
        (50, WeatherKind::Cloudy),
        (68, WeatherKind::Cloudy),
    ];
    for (code, kind) in cases {
        assert_eq!(icon_kind(code), kind, "code {code}");
    }
}

#[test]
fn temperature_text() {
    assert_eq!(temp_text(-3), "-3°");
    assert_eq!(temp_text(0), "0°");
    assert_eq!(temp_text(21), "21°");
}

fn black_box(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>) -> Option<(u16, u16, u16, u16)> {
    let mut b: Option<(u16, u16, u16, u16)> = None;
    let x_lo = u16::try_from(l::WEATHER_BUTTON.x).unwrap();
    let x_hi = u16::try_from(l::WEATHER_BUTTON.x + l::WEATHER_BUTTON.w).unwrap();
    for y in 0..120u16 {
        for x in x_lo..x_hi {
            if fb.pixel(x, y) == Some(Gray4::BLACK) {
                b = Some(b.map_or((x, y, x, y), |(a, c, d, e)| {
                    (a.min(x), c.min(y), d.max(x), e.max(y))
                }));
            }
        }
    }
    b
}

#[test]
fn drawing_stays_in_the_button_and_is_centred() {
    let r = l::WEATHER_BUTTON;
    for code in [0u8, 2, 3, 45, 61, 73, 95] {
        let mut fb = FrameBuffer::new_boxed();
        draw_weather_now(
            &mut fb,
            Some(WeatherNow {
                code,
                temp_c: -12,
                wind_kmh: None,
            }),
            false,
        );
        let (x0, y0, x1, y1) = black_box(&fb).unwrap();
        let (x0, y0, x1, y1) = (i32::from(x0), i32::from(y0), i32::from(x1), i32::from(y1));
        assert!(
            x0 >= r.x && x1 < r.x + r.w && y0 >= r.y && y1 < r.y + r.h,
            "code {code}: {x0},{y0} {x1},{y1}"
        );
        let left = x0 - r.x;
        let right = r.x + r.w - 1 - x1;
        assert!(
            (left - right).abs() <= 24,
            "code {code}: margins {left} {right}"
        );
    }
}

#[test]
fn missing_weather_draws_nothing() {
    let mut fb = FrameBuffer::new_boxed();
    draw_weather_now(&mut fb, None, false);
    assert_eq!(black_box(&fb), None);
}
