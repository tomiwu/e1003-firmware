//! Wall clock helpers: PCF8563 register coding (BCD, VL flag) and the Europe/Warsaw time
//! zone. Pure code; the firmware does the I2C and SNTP.
//!
//! The RTC keeps UTC. [`to_local`] gives Warsaw local time (CET, CEST from the last Sunday
//! of March 01:00 UTC to the last Sunday of October 01:00 UTC).

#[cfg(test)]
mod tests;

use crate::calendar::weekday;
use crate::contract::{Date, Month, Time};

/// First register of the time block (seconds).
pub const REG_SECONDS: u8 = 0x02;
/// Seconds register bit 7: the clock lost power; the time is not valid.
const VL: u8 = 0x80;
/// Months register bit 7: century (set for 2100-2199; this firmware uses 2000-2099).
const CENTURY: u8 = 0x80;
/// Earliest year that counts as a set clock.
pub const MIN_VALID_YEAR: u16 = 2025;

/// A UTC date and time with seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DateTime {
    /// Date.
    pub date: Date,
    /// Hour and minute.
    pub time: Time,
    /// Second 0-59.
    pub second: u8,
}

/// Why the RTC time cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtcError {
    /// The VL flag is set: the clock stopped (battery low or first power-up).
    LowVoltage,
    /// A register is not valid BCD or out of range.
    BadValue,
    /// The year is before [`MIN_VALID_YEAR`]: the clock was never set.
    NotSet,
}

impl core::fmt::Display for RtcError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let text = match self {
            RtcError::LowVoltage => "rtc stopped (VL flag)",
            RtcError::BadValue => "rtc register not valid",
            RtcError::NotSet => "rtc not set",
        };
        f.write_str(text)
    }
}

impl core::error::Error for RtcError {}

/// Packed BCD to binary. `None` when a digit is above 9.
#[must_use]
pub fn from_bcd(v: u8) -> Option<u8> {
    let (hi, lo) = (v >> 4, v & 0x0F);
    (hi <= 9 && lo <= 9).then_some(hi * 10 + lo)
}

/// Binary 0-99 to packed BCD. `None` above 99.
#[must_use]
pub fn to_bcd(v: u8) -> Option<u8> {
    (v <= 99).then_some(((v / 10) << 4) | (v % 10))
}

/// Decodes the 7 time registers (0x02-0x08: seconds, minutes, hours, days, weekdays,
/// century/months, years).
///
/// # Errors
/// VL flag set, a bad register, or a clock that was never set.
pub fn decode(regs: [u8; 7]) -> Result<DateTime, RtcError> {
    let [sec, min, hour, day, _weekday, month, year] = regs;
    if sec & VL != 0 {
        return Err(RtcError::LowVoltage);
    }
    let bcd = |v: u8, mask: u8| from_bcd(v & mask).ok_or(RtcError::BadValue);
    let year = 2000 + u16::from(bcd(year, 0xFF)?) + if month & CENTURY != 0 { 100 } else { 0 };
    let date = Date {
        year,
        month: bcd(month, 0x1F)?,
        day: bcd(day, 0x3F)?,
    };
    let time = Time {
        hour: bcd(hour, 0x3F)?,
        minute: bcd(min, 0x7F)?,
    };
    let t = DateTime {
        date,
        time,
        second: bcd(sec, 0x7F)?,
    };
    if !valid(t) {
        return Err(RtcError::BadValue);
    }
    if year < MIN_VALID_YEAR {
        return Err(RtcError::NotSet);
    }
    Ok(t)
}

fn valid(t: DateTime) -> bool {
    let month_ok = (1..=12).contains(&t.date.month);
    let days = Month {
        year: t.date.year,
        month: t.date.month,
    }
    .days();
    month_ok
        && (1..=days).contains(&t.date.day)
        && t.time.hour < 24
        && t.time.minute < 60
        && t.second < 60
}

/// Encodes a UTC time for the 7 time registers (VL cleared, weekday Sunday = 0).
/// `None` for a year outside 2000-2099 or a value out of range.
#[must_use]
pub fn encode(t: DateTime) -> Option<[u8; 7]> {
    if !valid(t) || !(2000..=2099).contains(&t.date.year) {
        return None;
    }
    let year = u8::try_from(t.date.year - 2000).ok()?;
    let sunday_first = (weekday(t.date) + 1) % 7;
    Some([
        to_bcd(t.second)?,
        to_bcd(t.time.minute)?,
        to_bcd(t.time.hour)?,
        to_bcd(t.date.day)?,
        sunday_first,
        to_bcd(t.date.month)?,
        to_bcd(year)?,
    ])
}

/// Day of the last Sunday of a month.
fn last_sunday(year: u16, month: u8) -> u8 {
    let days = Month { year, month }.days();
    let last = Date {
        year,
        month,
        day: days,
    };
    days - (weekday(last) + 1) % 7
}

/// True when Warsaw uses summer time (CEST, UTC+2) at this UTC time.
#[must_use]
pub fn is_summer_time(utc: DateTime) -> bool {
    let y = utc.date.year;
    let start = DateTime {
        date: Date {
            year: y,
            month: 3,
            day: last_sunday(y, 3),
        },
        time: Time { hour: 1, minute: 0 },
        second: 0,
    };
    let end = DateTime {
        date: Date {
            year: y,
            month: 10,
            day: last_sunday(y, 10),
        },
        time: Time { hour: 1, minute: 0 },
        second: 0,
    };
    start <= utc && utc < end
}

/// Local hour (Europe/Warsaw) at a UTC Unix time. `None` when the time is out of range.
#[must_use]
pub fn local_hour_at_unix(secs: u64) -> Option<u8> {
    from_unix(secs).map(|utc| to_local(utc).time.hour)
}

/// Warsaw local time for a UTC time.
#[must_use]
pub fn to_local(utc: DateTime) -> DateTime {
    let offset = if is_summer_time(utc) { 2 } else { 1 };
    add_hours(utc, offset)
}

fn add_hours(t: DateTime, hours: u8) -> DateTime {
    let h = t.time.hour + hours;
    if h < 24 {
        return DateTime {
            time: Time { hour: h, ..t.time },
            ..t
        };
    }
    DateTime {
        date: next_day(t.date),
        time: Time {
            hour: h - 24,
            ..t.time
        },
        ..t
    }
}

fn next_day(d: Date) -> Date {
    let days = Month {
        year: d.year,
        month: d.month,
    }
    .days();
    match (d.day < days, d.month < 12) {
        (true, _) => Date {
            day: d.day + 1,
            ..d
        },
        (false, true) => Date {
            month: d.month + 1,
            day: 1,
            ..d
        },
        (false, false) => Date {
            year: d.year + 1,
            month: 1,
            day: 1,
        },
    }
}

/// UTC date and time from Unix seconds (SNTP). `None` before 2000 or after 2099.
#[must_use]
pub fn from_unix(secs: u64) -> Option<DateTime> {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let mut date = Date {
        year: 1970,
        month: 1,
        day: 1,
    };
    let mut left = days;
    while left > 0 {
        let feb = Month {
            year: date.year,
            month: 2,
        }
        .days();
        let year_days = if feb == 29 { 366 } else { 365 };
        if left >= year_days && date.month == 1 && date.day == 1 {
            left -= year_days;
            date.year += 1;
        } else {
            date = next_day(date);
            left -= 1;
        }
    }
    let hour = u8::try_from(rem / 3600).ok()?;
    let minute = u8::try_from(rem % 3600 / 60).ok()?;
    let second = u8::try_from(rem % 60).ok()?;
    let t = DateTime {
        date,
        time: Time { hour, minute },
        second,
    };
    (2000..=2099).contains(&date.year).then_some(t)
}

/// Unix seconds of a UTC date and time (years 1970 and later).
#[must_use]
pub fn to_unix(t: DateTime) -> u64 {
    let years: u64 = (1970..t.date.year)
        .map(|y| {
            if (Month { year: y, month: 2 }).days() == 29 {
                366
            } else {
                365
            }
        })
        .sum();
    let months: u64 = (1..t.date.month)
        .map(|m| {
            u64::from(
                Month {
                    year: t.date.year,
                    month: m,
                }
                .days(),
            )
        })
        .sum();
    let days = years + months + u64::from(t.date.day.saturating_sub(1));
    days * 86_400
        + u64::from(t.time.hour) * 3600
        + u64::from(t.time.minute) * 60
        + u64::from(t.second)
}

/// The cached screen may be shown only with a valid clock (as the old `boot_cache`): with
/// a wrong date, "today" and the stale icon would be wrong.
#[must_use]
pub fn cache_usable(rtc: Result<DateTime, RtcError>) -> bool {
    rtc.is_ok()
}

fn http_month(s: &str) -> Option<u8> {
    match s {
        "Jan" => Some(1),
        "Feb" => Some(2),
        "Mar" => Some(3),
        "Apr" => Some(4),
        "May" => Some(5),
        "Jun" => Some(6),
        "Jul" => Some(7),
        "Aug" => Some(8),
        "Sep" => Some(9),
        "Oct" => Some(10),
        "Nov" => Some(11),
        "Dec" => Some(12),
        _ => None,
    }
}

/// Parses an HTTP `Date` header in IMF-fixdate form (`Day, DD Mon YYYY HH:MM:SS GMT`).
#[must_use]
pub fn parse_http_date(bytes: &[u8]) -> Option<DateTime> {
    let text = core::str::from_utf8(bytes).ok()?.trim();
    let rest = text.split_once(',').map_or(text, |(_, tail)| tail.trim());
    let mut words = rest.split_whitespace();
    let day: u8 = words.next()?.parse().ok()?;
    let month = http_month(words.next()?)?;
    let year: u16 = words.next()?.parse().ok()?;
    let mut hms = words.next()?.split(':');
    let hour: u8 = hms.next()?.parse().ok()?;
    let minute: u8 = hms.next()?.parse().ok()?;
    let second: u8 = hms.next()?.parse().ok()?;
    let zone = words.next()?;
    if !(zone.eq_ignore_ascii_case("GMT") || zone.eq_ignore_ascii_case("UTC")) {
        return None;
    }
    if words.next().is_some() {
        return None;
    }
    if !(1..=31).contains(&day) || !(2000..=2099).contains(&year) {
        return None;
    }
    Some(DateTime {
        date: Date { year, month, day },
        time: Time { hour, minute },
        second,
    })
}
