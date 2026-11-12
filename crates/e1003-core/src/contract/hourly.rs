//! Server-shaped `weather.hourly` and WMO-like icons from cloud cover (issue #159).

#[cfg(test)]
mod tests;

use alloc::string::String;
use alloc::vec::Vec;

use serde_json::Value;

use serde::Deserialize;

use super::raw;
use super::{HourlyEntry, MAX_HOURLY, Time};

#[derive(Deserialize)]
struct HourItem {
    time: String,
    temp: f64,
    precip: f64,
    icon: u8,
    #[serde(default)]
    cloud: Option<u8>,
}

/// WMO-like code from cloud cover, precipitation and temperature when the server sends no icon.
#[must_use]
pub fn hourly_icon(cloud: u8, precip_mm: f64, temp_c: f64) -> u8 {
    if precip_mm > 0.0 {
        return if temp_c <= 0.0 { 71 } else { 61 };
    }
    if cloud <= 25 {
        0
    } else if cloud <= 75 {
        2
    } else {
        3
    }
}

/// Parses `weather.hourly`. A list keeps times from JSON. An object needs `fetch_hour`.
#[must_use]
pub(super) fn hourly(value: Option<Value>, fetch_hour: Option<u8>) -> Vec<HourlyEntry> {
    let Some(value) = value else {
        return Vec::new();
    };
    match value {
        Value::Array(items) => hourly_list(items),
        Value::Object(map) => hourly_object(&map, fetch_hour),
        _ => Vec::new(),
    }
}

fn hourly_list(items: Vec<Value>) -> Vec<HourlyEntry> {
    items
        .into_iter()
        .filter_map(|v| {
            serde_json::from_value(v)
                .ok()
                .and_then(|i: HourItem| hour_list_item(&i))
        })
        .take(MAX_HOURLY)
        .collect()
}

fn hour_list_item(item: &HourItem) -> Option<HourlyEntry> {
    let (temp_tenths, precip_hundredths) = scaled_temp_precip(item.temp, item.precip)?;
    Some(HourlyEntry {
        time: Time::parse(&item.time)?,
        temp_tenths,
        precip_hundredths,
        code: item.icon,
        cloud_percent: Some(
            item.cloud
                .unwrap_or_else(|| cloud_percent_value(item.icon, item.precip)),
        ),
    })
}

fn hourly_object(map: &serde_json::Map<String, Value>, fetch_hour: Option<u8>) -> Vec<HourlyEntry> {
    let Some(fetch_hour) = fetch_hour else {
        return Vec::new();
    };
    let Some(temps) = map.get("temp").and_then(nums_f64) else {
        return Vec::new();
    };
    let Some(precips) = map.get("precip").and_then(nums_f64) else {
        return Vec::new();
    };
    let Some(clouds) = map.get("cloud").and_then(nums_cloud) else {
        return Vec::new();
    };
    let n = temps
        .len()
        .min(precips.len())
        .min(clouds.len())
        .min(MAX_HOURLY);
    let mut out = Vec::with_capacity(n);
    for (i, ((temp, precip), cloud)) in temps
        .iter()
        .zip(precips.iter())
        .zip(clouds.iter())
        .take(n)
        .enumerate()
    {
        if let Some(entry) = hour_object_item(fetch_hour, i, *temp, *precip, *cloud) {
            out.push(entry);
        }
    }
    out
}

fn hour_object_item(
    fetch_hour: u8,
    index: usize,
    temp: f64,
    precip: f64,
    cloud: u8,
) -> Option<HourlyEntry> {
    let (temp_tenths, precip_hundredths) = scaled_temp_precip(temp, precip)?;
    Some(HourlyEntry {
        time: hour_at_index(fetch_hour, index)?,
        temp_tenths,
        precip_hundredths,
        code: hourly_icon(cloud, precip, temp),
        cloud_percent: Some(cloud),
    })
}

/// Cloud cover percent inferred from a WMO-like weather code when the server sends no cloud field.
#[must_use]
pub(crate) fn cloud_percent_from_weather_code(code: u8) -> u8 {
    match code {
        0 => 10,
        3 => 90,
        61 | 71 | 80 | 95 => 80,
        _ => 50,
    }
}

fn cloud_percent_value(icon: u8, precip: f64) -> u8 {
    if precip > 0.0 {
        return 80;
    }
    cloud_percent_from_weather_code(icon)
}

fn scaled_temp_precip(temp: f64, precip: f64) -> Option<(i16, u16)> {
    let temp_tenths = raw::scaled(temp, 10.0, -99.9, 99.9)?;
    let precip_hundredths = u16::try_from(raw::scaled(precip, 100.0, 0.0, 99.99)?).ok()?;
    Some((temp_tenths, precip_hundredths))
}

fn hour_at_index(fetch_hour: u8, index: usize) -> Option<Time> {
    let idx = u16::try_from(index).ok()?;
    let hour = (u16::from(fetch_hour) + idx) % 24;
    Some(Time {
        hour: u8::try_from(hour).ok()?,
        minute: 0,
    })
}

fn nums_f64(value: &Value) -> Option<Vec<f64>> {
    let Value::Array(items) = value else {
        return None;
    };
    let mut out = Vec::with_capacity(items.len());
    for v in items {
        let Value::Number(n) = v else {
            return None;
        };
        out.push(n.as_f64()?);
    }
    Some(out)
}

fn nums_cloud(value: &Value) -> Option<Vec<u8>> {
    let Value::Array(items) = value else {
        return None;
    };
    let mut out = Vec::with_capacity(items.len());
    for v in items {
        out.push(cloud_percent(v)?);
    }
    Some(out)
}

fn cloud_percent(value: &Value) -> Option<u8> {
    let Value::Number(n) = value else {
        return None;
    };
    let f = n.as_f64()?;
    if !(0.0..=100.0).contains(&f) {
        return None;
    }
    let shifted = f + 0.5;
    // In range (checked above), so the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation)]
    let whole = shifted as i16;
    u8::try_from(whole).ok()
}
