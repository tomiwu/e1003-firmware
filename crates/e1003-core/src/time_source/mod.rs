//! Wall time for boot, cache and paint. The RTC VL flag and SNTP set validity (issue 106).

#[cfg(test)]
mod tests;

use crate::clock::{self, DateTime, RtcError};
use crate::contract::{Data, Date};
use crate::home::{BootView, Home};
use crate::offline_screen::OfflineView;

/// Validity of the wall clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeSource {
    utc: Option<DateTime>,
}

impl TimeSource {
    /// No valid time yet.
    #[must_use]
    pub fn unset() -> Self {
        Self { utc: None }
    }

    /// The UTC wall clock held by the firmware paint context.
    #[must_use]
    pub fn from_utc(utc: Option<DateTime>) -> Self {
        Self { utc }
    }

    /// The result of an RTC read at boot or in the idle loop.
    #[must_use]
    pub fn from_rtc(read: Result<DateTime, RtcError>) -> Self {
        Self { utc: read.ok() }
    }

    /// UTC now when the time is valid.
    #[must_use]
    pub fn utc(self) -> Option<DateTime> {
        self.utc
    }

    /// True when the RTC time must not be used (VL set or no clock).
    #[must_use]
    pub fn is_unknown(self) -> bool {
        self.utc.is_none()
    }

    /// Local date for "today" and the cache month. `None` when the time is invalid.
    #[must_use]
    pub fn today(self) -> Option<Date> {
        self.utc.map(|u| clock::to_local(u).date)
    }

    /// True when cached JSON may be shown (valid clock).
    #[must_use]
    pub fn cache_ok(self) -> bool {
        self.utc.is_some()
    }

    /// Merges SNTP after Wi-Fi. The second value is true when SNTP gave a new time and the
    /// firmware must write the RTC (SNTP corrects drift even when the RTC time was valid).
    #[must_use]
    pub fn apply_sntp(self, sntp: Option<DateTime>) -> (Self, bool) {
        let Some(utc) = sntp else {
            return (self, false);
        };
        (Self { utc: Some(utc) }, true)
    }
}

/// Longest SNTP wait before the fetch when the RTC time is not valid, in seconds (issue 128).
pub const SNTP_WAIT_CAP_S: u64 = 3;

/// True when the month fetch may start before SNTP returns (RTC time is valid).
#[must_use]
pub fn fetch_before_sntp(ts: TimeSource) -> bool {
    !ts.is_unknown()
}

/// Seconds to wait for SNTP before the fetch. Zero when [`fetch_before_sntp`] is true.
#[must_use]
pub fn sntp_wait_cap_s(ts: TimeSource) -> u64 {
    if fetch_before_sntp(ts) {
        0
    } else {
        SNTP_WAIT_CAP_S
    }
}

/// UTC for the fetch after Wi-Fi. Uses the RTC time when it is valid.
#[must_use]
pub fn utc_for_fetch(ts: TimeSource) -> Option<DateTime> {
    ts.utc()
}

/// Applies SNTP from the pre-fetch wait and the HTTP `Date` header when the clock is still
/// unknown.
#[must_use]
pub fn after_wifi_sync(
    ts: TimeSource,
    sntp_before_fetch: Option<DateTime>,
    http_date: Option<DateTime>,
) -> TimeSource {
    let ts = ts.apply_sntp(sntp_before_fetch).0;
    merge_http_date(ts, http_date)
}

/// Uses the HTTP `Date` header only when the clock is still unknown.
#[must_use]
pub fn merge_http_date(ts: TimeSource, http_date: Option<DateTime>) -> TimeSource {
    if ts.is_unknown() {
        TimeSource::from_utc(http_date)
    } else {
        ts
    }
}

/// What the default build paints before idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintKind {
    /// VL set or no clock: offline screen, no calendar.
    TimeNotSet,
    /// Valid clock but no parsed data.
    OfflineNoData,
    /// The home calendar.
    Calendar,
}

/// Picks the screen. With invalid time the calendar is never drawn, even when cache data exists.
#[must_use]
pub fn paint_kind(ts: TimeSource, data: Option<&Data>) -> PaintKind {
    if ts.is_unknown() {
        return PaintKind::TimeNotSet;
    }
    match data {
        None => PaintKind::OfflineNoData,
        Some(_) => PaintKind::Calendar,
    }
}

fn offline_hash(utc: Option<DateTime>, offline: bool) -> u64 {
    OfflineView {
        utc,
        offline,
        dot: false,
        battery: None,
    }
    .state_hash()
}

/// Hash of the frame that [`paint_kind`] would draw.
#[must_use]
pub fn frame_hash(ts: TimeSource, data: &Data, data_hash: u64, offline: bool) -> u64 {
    match paint_kind(ts, Some(data)) {
        PaintKind::TimeNotSet | PaintKind::OfflineNoData => offline_hash(ts.utc(), offline),
        PaintKind::Calendar => {
            let Some(utc) = ts.utc() else {
                return offline_hash(None, offline);
            };
            let home = Home::at_boot(
                data,
                &BootView {
                    utc,
                    last_good: clock::to_unix(utc),
                    offline,
                    dot: false,
                    battery: None,
                },
            );
            home.state_hash(data_hash)
        }
    }
}

/// True when the panel must refresh after SNTP sets a valid time.
#[must_use]
pub fn redraw_after_time_valid(
    before: TimeSource,
    after: TimeSource,
    hash_before: u64,
    hash_after: u64,
) -> bool {
    before.is_unknown() && after.utc().is_some() && hash_before != hash_after
}
