//! Unit tests for hourly icon and object parsing.

use alloc::format;
use alloc::vec::Vec;
use core::fmt::Write;

use serde_json::json;

use crate::contract::{Time, parse_with_fetch_hour};
use crate::home::{WeatherMode, weather_mode_for_data};
use crate::layout as l;

use super::hourly;
use super::hourly_icon;

#[test]
fn hourly_icon_rules() {
    assert_eq!(hourly_icon(10, 0.5, 5.0), 61);
    assert_eq!(hourly_icon(80, 0.2, -1.0), 71);
    assert_eq!(hourly_icon(10, 0.0, 5.0), 0);
    assert_eq!(hourly_icon(50, 0.0, 5.0), 2);
    assert_eq!(hourly_icon(90, 0.0, 5.0), 3);
    assert_eq!(hourly_icon(25, 0.0, 0.0), 0);
    assert_eq!(hourly_icon(75, 0.0, 0.0), 2);
}

#[test]
fn object_hour_index_zero_is_fetch_hour() {
    let value = json!({
        "temp": [7.0, 8.0],
        "precip": [0.0, 0.1],
        "cloud": [40, 90]
    });
    let entries = hourly(Some(value), Some(16));
    assert_eq!(entries.len(), 2);
    assert_eq!(
        entries[0].time,
        Time {
            hour: 16,
            minute: 0
        }
    );
    assert_eq!(
        entries[1].time,
        Time {
            hour: 17,
            minute: 0
        }
    );
    assert_eq!(entries[1].code, 61);
}

#[test]
fn object_without_fetch_hour_is_empty() {
    let value = json!({"temp": [1.0], "precip": [0.0], "cloud": [0]});
    assert_eq!(hourly(Some(value), None), Vec::new());
}

#[test]
fn length_mismatch_uses_shortest_array() {
    let value = json!({
        "temp": [1.0, 2.0, 3.0],
        "precip": [0.0, 0.0],
        "cloud": [0, 10, 20, 30]
    });
    let entries = hourly(Some(value), Some(12));
    assert_eq!(entries.len(), 2);
}

#[test]
fn missing_precip_gives_empty_hourly_keeps_now() {
    let body = br#"{"month":"2031-03","events":[],"weather":{"now":{"temp":6.4,"icon":61},"hourly":{"temp":[1.0],"cloud":[50]}}}"#;
    let data = parse_with_fetch_hour(body, Some(16)).unwrap();
    assert_eq!(data.weather_hourly, Vec::new());
    assert_eq!(data.weather_now.unwrap().code, 61);
}

#[test]
fn captured_weather_object_is_not_hidden_with_room() {
    const CAPTURED: &str =
        include_str!("../../../tests/fixtures/valid/weather-captured-object.json");
    let weather: serde_json::Value = serde_json::from_str(CAPTURED).unwrap();
    let body = format!(
        r#"{{"v":1,"month":"2031-03","events":[
            {{"date":"2031-03-10","title":"E1","start":"08:00","end":"09:00"}},
            {{"date":"2031-03-10","title":"E2","start":"10:00","end":"11:00"}},
            {{"date":"2031-03-10","title":"E3","start":"13:00","end":"14:00"}},
            {{"date":"2031-03-10","title":"E4","start":"16:00","end":"17:00"}}
        ],"weather":{weather}}}"#
    );
    let data = parse_with_fetch_hour(body.as_bytes(), Some(16)).unwrap();
    assert_ne!(data.weather_hourly, Vec::new());
    let room = l::LIST_BOTTOM - l::LIST_TOP;
    assert_ne!(
        weather_mode_for_data(&data, false, 4, room),
        WeatherMode::Hidden
    );
    assert_eq!(data.weather_hourly[0].time.hour, 16);
}

fn arrays_body(timed: usize) -> alloc::string::String {
    let mut events = alloc::string::String::new();
    for i in 0..timed {
        if i > 0 {
            events.push(',');
        }
        let h = 8 + i;
        let _ = write!(
            events,
            r#"{{"date":"2031-03-10","title":"Slot {i}","start":"{h:02}:00","end":"{h:02}:30"}}"#
        );
    }
    let hourly = r#""hourly":{"temp":[5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,5,6,7,8],"precip":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0],"cloud":[10,10,20,20,30,30,40,40,50,50,60,60,70,70,80,80,90,90,100,100,50,50,25,25]}"#;
    format!(
        r#"{{"v":1,"month":"2031-03","events":[{events}],"weather":{{"now":{{"temp":7,"icon":2}},"#,
    ) + hourly
        + "}}"
}

const ROOM: i32 = l::LIST_BOTTOM - l::LIST_TOP;

#[test]
fn object_arrays_mode_by_timed_event_count() {
    let cases = [
        (0, WeatherMode::Full),
        (4, WeatherMode::Full),
        (7, WeatherMode::Compact),
    ];
    for (timed, want) in cases {
        let data = parse_with_fetch_hour(arrays_body(timed).as_bytes(), Some(10)).unwrap();
        assert_ne!(data.weather_hourly, Vec::new(), "timed {timed}");
        assert_eq!(
            weather_mode_for_data(&data, false, timed, ROOM),
            want,
            "timed {timed}"
        );
    }
    let data = parse_with_fetch_hour(arrays_body(12).as_bytes(), Some(10)).unwrap();
    assert_eq!(
        weather_mode_for_data(&data, false, 12, ROOM),
        WeatherMode::Hidden
    );
}
