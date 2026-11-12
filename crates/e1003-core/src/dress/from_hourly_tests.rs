//! Dress-from-hourly rule tests (issue #206). Invented data only.

use alloc::vec::Vec;

use crate::contract::{Date, DressIcon, HourlyEntry, Time, dress_for_today};

use super::from_hourly::{MORNING_END, MORNING_START, from_hourly};
use super::resolve::{DressSource, dress_fetch_log, dress_for_day, dress_source};

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

fn hour(h: u8, temp: f64, precip: f64, cloud: u8) -> HourlyEntry {
    let temp_shifted = if temp < 0.0 {
        temp * 10.0 - 0.5
    } else {
        temp * 10.0 + 0.5
    };
    let precip_scaled = precip * 100.0 + 0.5;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let precip_hundredths = precip_scaled as u16;
    #[allow(clippy::cast_possible_truncation)]
    let temp_tenths = temp_shifted as i16;
    HourlyEntry {
        time: Time { hour: h, minute: 0 },
        temp_tenths,
        precip_hundredths,
        code: 2,
        cloud_percent: Some(cloud),
    }
}

fn takes(dress: &crate::contract::Dress) -> Vec<(DressIcon, bool)> {
    dress
        .items
        .iter()
        .map(|i| (i.icon, i.take))
        .collect::<Vec<_>>()
}

#[test]
fn morning_window_is_six_to_twelve_exclusive() {
    assert_eq!(MORNING_START, 6);
    assert_eq!(MORNING_END, 12);
}

#[test]
fn cold_morning_recommends_winter_set() {
    let hourly = (6..12)
        .map(|h| hour(h, 2.0 + f64::from(h - 6) * 0.2, 0.0, 50))
        .collect::<Vec<_>>();
    let dress = from_hourly(TODAY, &hourly, Time { hour: 9, minute: 0 }, None).unwrap();
    assert_eq!(dress.temp_c, 2);
    assert!(takes(&dress).contains(&(DressIcon::Jacket, true)));
    assert!(takes(&dress).contains(&(DressIcon::Hat, true)));
    assert!(takes(&dress).contains(&(DressIcon::Gloves, true)));
    assert!(takes(&dress).contains(&(DressIcon::Scarf, true)));
}

#[test]
fn mild_morning_recommends_jacket_and_layer() {
    let hourly = (6..12).map(|h| hour(h, 8.0, 0.0, 40)).collect::<Vec<_>>();
    let dress = from_hourly(TODAY, &hourly, Time { hour: 9, minute: 0 }, None).unwrap();
    assert_eq!(dress.temp_c, 8);
    assert_eq!(
        takes(&dress),
        [(DressIcon::Jacket, true), (DressIcon::Layer, true)]
    );
}

#[test]
fn warm_morning_recommends_layer_only() {
    let hourly = (6..12).map(|h| hour(h, 16.0, 0.0, 40)).collect::<Vec<_>>();
    let dress = from_hourly(TODAY, &hourly, Time { hour: 9, minute: 0 }, None).unwrap();
    assert_eq!(takes(&dress), [(DressIcon::Layer, true)]);
}

#[test]
fn hot_morning_recommends_tshirt_and_shorts() {
    let hourly = (6..12).map(|h| hour(h, 25.0, 0.0, 10)).collect::<Vec<_>>();
    let dress = from_hourly(TODAY, &hourly, Time { hour: 9, minute: 0 }, None).unwrap();
    assert!(takes(&dress).contains(&(DressIcon::Tshirt, true)));
    assert!(takes(&dress).contains(&(DressIcon::Shorts, true)));
}

#[test]
fn rainy_morning_adds_umbrella_and_heavy_rain_gear() {
    let hourly = Vec::from([
        hour(6, 10.0, 0.0, 80),
        hour(7, 10.0, 0.3, 80),
        hour(8, 10.0, 1.0, 80),
        hour(9, 10.0, 2.0, 80),
        hour(10, 10.0, 1.5, 80),
        hour(11, 10.0, 0.0, 80),
    ]);
    let dress = from_hourly(TODAY, &hourly, Time { hour: 9, minute: 0 }, None).unwrap();
    assert!(takes(&dress).contains(&(DressIcon::Umbrella, true)));
    assert!(takes(&dress).contains(&(DressIcon::Raincoat, true)));
    assert!(takes(&dress).contains(&(DressIcon::Boots, true)));
}

#[test]
fn sunny_morning_adds_sunglasses() {
    let hourly = (6..12).map(|h| hour(h, 17.0, 0.0, 10)).collect::<Vec<_>>();
    let dress = from_hourly(TODAY, &hourly, Time { hour: 9, minute: 0 }, None).unwrap();
    assert!(takes(&dress).contains(&(DressIcon::Sunglasses, true)));
}

#[test]
fn after_twelve_uses_six_hours_from_now() {
    let hourly = (13..24).map(|h| hour(h, 14.0, 0.0, 30)).collect::<Vec<_>>();
    let now = Time {
        hour: 14,
        minute: 30,
    };
    let dress = from_hourly(TODAY, &hourly, now, None).unwrap();
    assert_eq!(dress.temp_c, 14);
    assert_eq!(takes(&dress), [(DressIcon::Layer, true)]);
}

#[test]
fn server_block_wins_over_hourly() {
    let body = include_bytes!("../../tests/fixtures/valid/dress-four.json");
    let data = crate::contract::parse(body).unwrap();
    let server = dress_for_today(data.dress.as_ref(), TODAY).unwrap();
    let resolved = dress_for_day(
        data.dress.as_ref(),
        TODAY,
        &data.weather_hourly,
        Time {
            hour: 10,
            minute: 0,
        },
        data.weather_now,
    )
    .unwrap();
    assert_eq!(resolved, *server);
    assert_eq!(
        dress_source(
            data.dress.as_ref(),
            TODAY,
            &data.weather_hourly,
            Time {
                hour: 10,
                minute: 0,
            },
            data.weather_now,
        ),
        DressSource::Server
    );
}

#[test]
fn hourly_source_when_no_server_block() {
    let hourly = (6..12).map(|h| hour(h, 8.0, 0.0, 40)).collect::<Vec<_>>();
    let now = Time {
        hour: 10,
        minute: 0,
    };
    assert_eq!(
        dress_source(None, TODAY, &hourly, now, None),
        DressSource::Hourly
    );
    assert_eq!(dress_fetch_log(DressSource::Hourly), "dress: hourly");
}

#[test]
fn dress_fetch_log_lines() {
    assert_eq!(dress_fetch_log(DressSource::Server), "dress: server");
    assert_eq!(dress_fetch_log(DressSource::None), "dress: none");
}
