//! Build a dress set from `weather.hourly` when the server sends no block (issue #206).

use alloc::vec;
use alloc::vec::Vec;

use crate::contract::{
    Date, Dress, DressIcon, DressItem, HourlyEntry, MAX_DRESS_ITEMS, Time, WeatherNow,
};

/// Local hour when the morning window starts (issue #147).
pub const MORNING_START: u8 = 6;
/// Local hour after the morning window (exclusive).
pub const MORNING_END: u8 = 12;
/// Hours to use after 12:00 when the morning window has no data.
const FALLBACK_HOURS: usize = 6;

/// Builds today's dress from hourly weather. Returns `None` when there is no usable weather.
#[must_use]
pub fn from_hourly(
    today: Date,
    hourly: &[HourlyEntry],
    now: Time,
    weather_now: Option<WeatherNow>,
) -> Option<Dress> {
    let stats = window_stats(hourly, now, weather_now)?;
    let mut items = temp_items(stats.min_temp_c);
    push_precip_items(&mut items, stats.precip_sum_mm, stats.max_precip_mm);
    push_sunglasses(&mut items, stats.min_cloud, stats.max_temp_c);
    if items.is_empty() {
        return None;
    }
    items.truncate(MAX_DRESS_ITEMS);
    Some(Dress {
        date: today,
        temp_c: round_temp(stats.min_temp_c),
        items,
    })
}

struct WindowStats {
    min_temp_c: f64,
    max_temp_c: f64,
    precip_sum_mm: f64,
    max_precip_mm: f64,
    min_cloud: u8,
}

fn window_stats(
    hourly: &[HourlyEntry],
    now: Time,
    weather_now: Option<WeatherNow>,
) -> Option<WindowStats> {
    let picked = pick_window(hourly, now);
    if picked.is_empty() {
        return stats_from_now(weather_now);
    }
    Some(stats_from_hours(&picked))
}

fn pick_window(hourly: &[HourlyEntry], now: Time) -> Vec<&HourlyEntry> {
    let morning: Vec<_> = hourly
        .iter()
        .filter(|e| (MORNING_START..MORNING_END).contains(&e.time.hour))
        .collect();
    if !morning.is_empty() {
        return morning;
    }
    hourly
        .iter()
        .filter(|e| at_or_after(e.time, now))
        .take(FALLBACK_HOURS)
        .collect()
}

fn at_or_after(hour: Time, now: Time) -> bool {
    hour.hour > now.hour || (hour.hour == now.hour && hour.minute >= now.minute)
}

fn stats_from_hours(hours: &[&HourlyEntry]) -> WindowStats {
    let mut min_temp = f64::MAX;
    let mut max_temp = f64::MIN;
    let mut precip_sum = 0.0_f64;
    let mut max_precip = 0.0_f64;
    let mut min_cloud = u8::MAX;
    for entry in hours {
        let temp = temp_c(entry);
        let precip = precip_mm(entry);
        min_temp = min_temp.min(temp);
        max_temp = max_temp.max(temp);
        precip_sum += precip;
        max_precip = max_precip.max(precip);
        min_cloud = min_cloud.min(cloud_percent(entry));
    }
    WindowStats {
        min_temp_c: min_temp,
        max_temp_c: max_temp,
        precip_sum_mm: precip_sum,
        max_precip_mm: max_precip,
        min_cloud,
    }
}

fn stats_from_now(now: Option<WeatherNow>) -> Option<WindowStats> {
    let now = now?;
    let temp = f64::from(now.temp_c);
    let cloud = infer_cloud_from_code(now.code);
    Some(WindowStats {
        min_temp_c: temp,
        max_temp_c: temp,
        precip_sum_mm: 0.0,
        max_precip_mm: 0.0,
        min_cloud: cloud,
    })
}

fn temp_c(entry: &HourlyEntry) -> f64 {
    f64::from(entry.temp_tenths) / 10.0
}

fn precip_mm(entry: &HourlyEntry) -> f64 {
    f64::from(entry.precip_hundredths) / 100.0
}

fn cloud_percent(entry: &HourlyEntry) -> u8 {
    entry
        .cloud_percent
        .unwrap_or_else(|| infer_cloud_from_code(entry.code))
}

fn infer_cloud_from_code(code: u8) -> u8 {
    if matches!(code, 61 | 71 | 80 | 95) {
        return 80;
    }
    match code {
        0 => 10,
        3 => 90,
        _ => 50,
    }
}

fn round_temp(temp: f64) -> i16 {
    if !(temp > -99.5 && temp < 99.5) {
        return 0;
    }
    let shifted = if temp < 0.0 { temp - 0.5 } else { temp + 0.5 };
    // In range (checked above), so the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation)]
    let whole = shifted as i16;
    whole
}

fn temp_items(min_temp: f64) -> Vec<DressItem> {
    if min_temp < 5.0 {
        return vec![
            item(DressIcon::Jacket, true),
            item(DressIcon::Hat, true),
            item(DressIcon::Gloves, true),
            item(DressIcon::Scarf, true),
        ];
    }
    if min_temp < 12.0 {
        return vec![item(DressIcon::Jacket, true), item(DressIcon::Layer, true)];
    }
    if min_temp < 20.0 {
        return vec![item(DressIcon::Layer, true)];
    }
    let mut items = vec![item(DressIcon::Tshirt, true)];
    if min_temp >= 24.0 {
        items.push(item(DressIcon::Shorts, true));
    }
    items
}

fn push_precip_items(items: &mut Vec<DressItem>, sum_mm: f64, max_mm: f64) {
    if sum_mm >= 0.5 || max_mm >= 0.2 {
        items.push(item(DressIcon::Umbrella, true));
    }
    if sum_mm >= 3.0 || max_mm >= 3.0 {
        items.push(item(DressIcon::Raincoat, true));
        items.push(item(DressIcon::Boots, true));
    }
}

fn push_sunglasses(items: &mut Vec<DressItem>, min_cloud: u8, max_temp: f64) {
    if min_cloud <= 20 && max_temp >= 15.0 {
        items.push(item(DressIcon::Sunglasses, true));
    }
}

fn item(icon: DressIcon, take: bool) -> DressItem {
    DressItem { icon, take }
}
