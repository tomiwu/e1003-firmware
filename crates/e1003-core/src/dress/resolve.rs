//! Server dress block or hourly-derived dress for today (issue #206).

use crate::contract::{
    Date, Dress, HourlyEntry, Time, WeatherNow, dress_for_today as server_dress_for_today,
};

use super::from_hourly;

/// Where the dress set came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DressSource {
    /// The server sent a `dress` block for today.
    Server,
    /// The device built the set from `weather.hourly`.
    Hourly,
    /// No dress set is available.
    None,
}

/// Dress for today: the server block wins over an hourly calculation.
#[must_use]
pub fn dress_for_day(
    server: Option<&Dress>,
    today: Date,
    hourly: &[HourlyEntry],
    now: Time,
    weather_now: Option<WeatherNow>,
) -> Option<Dress> {
    if let Some(dress) = server_dress_for_today(server, today) {
        return Some(dress.clone());
    }
    from_hourly::from_hourly(today, hourly, now, weather_now)
}

/// True when a server or hourly dress set exists for today.
#[must_use]
pub fn has_dress_for_day(
    server: Option<&Dress>,
    today: Date,
    hourly: &[HourlyEntry],
    now: Time,
    weather_now: Option<WeatherNow>,
) -> bool {
    if server_dress_for_today(server, today).is_some() {
        return true;
    }
    from_hourly::from_hourly(today, hourly, now, weather_now).is_some()
}

/// Classifies the dress source for logging once per fetch.
#[must_use]
pub fn dress_source(
    server: Option<&Dress>,
    today: Date,
    hourly: &[HourlyEntry],
    now: Time,
    weather_now: Option<WeatherNow>,
) -> DressSource {
    if server_dress_for_today(server, today).is_some() {
        return DressSource::Server;
    }
    if from_hourly::from_hourly(today, hourly, now, weather_now).is_some() {
        return DressSource::Hourly;
    }
    DressSource::None
}

/// Log line once per fetch.
#[must_use]
pub const fn dress_fetch_log(source: DressSource) -> &'static str {
    match source {
        DressSource::Server => "dress: server",
        DressSource::Hourly => "dress: hourly",
        DressSource::None => "dress: none",
    }
}
