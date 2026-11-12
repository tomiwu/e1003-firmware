//! Refresh policy (ADR 0004): which panel areas to refresh, and with which waveform.
//!
//! [`refresh_plan`] is a pure function. The firmware keeps the [`RefreshCounters`] that the
//! plan returns (RTC memory) and passes them back on the next call.

#[cfg(test)]
mod tests;

use alloc::vec::Vec;

use crate::contract::Date;
use crate::framebuffer::Area;

/// Every this many partial refreshes, the next refresh is a full GC16 instead.
pub const FULL_EVERY: u8 = 5;
/// Local hour from which the first refresh of a day starts with INIT.
pub const DAILY_INIT_HOUR: u8 = 3;

/// Waveform of one refresh step. The firmware maps it to the driver mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshMode {
    /// Clears the panel to white (removes ghosting).
    Init,
    /// Fast 1-bit update (touch feedback).
    Du,
    /// 16 greys, less flashing (kept for the driver map; policy uses [`Self::Gc16`]).
    Gl16,
    /// 16 greys (full refresh, and each partial content area after issue 212).
    Gc16,
}

/// Why the screen changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshReason {
    /// Button or touch press feedback.
    Press,
    /// Another day, page or view.
    ViewChange,
    /// New data from the server.
    NewData,
    /// Another month.
    MonthChange,
    /// Timer wake (status icons, day change).
    Timer,
    /// First frame after a cold boot.
    Boot,
    /// The view leaves the payment list (UI spec v6, section 9).
    LeavePaymentList,
    /// The device returns to the main screen after the idle timeout.
    IdleReturn,
    /// First showing of a new QR payload. Ghosting breaks a scan.
    NewQr,
}

/// True when `qr` differs from the QR payload hash `last_shown`.
///
/// The caller uses [`RefreshReason::NewQr`] when this is true.
#[must_use]
pub fn is_new_qr(last_shown: Option<u64>, qr: u64) -> bool {
    last_shown != Some(qr)
}

/// The reason of a repaint that shows `shown` (the hash of the QR on the screen). A new QR
/// turns a press, view change or timer refresh into [`RefreshReason::NewQr`]. `last` keeps the
/// QR that was shown; it is `None` when no QR is on the screen.
pub fn qr_reason(
    last: &mut Option<u64>,
    shown: Option<u64>,
    reason: RefreshReason,
) -> RefreshReason {
    let new = shown.is_some_and(|qr| is_new_qr(*last, qr));
    *last = shown;
    let partial = matches!(
        reason,
        RefreshReason::Press | RefreshReason::ViewChange | RefreshReason::Timer
    );
    if new && partial {
        RefreshReason::NewQr
    } else {
        reason
    }
}

/// Local date and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    /// Local date.
    pub date: Date,
    /// Hour 0-23.
    pub hour: u8,
    /// Minute 0-59.
    pub minute: u8,
}

/// State that the policy keeps between refreshes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefreshCounters {
    /// Partial refreshes since the last full GC16.
    pub partials: u8,
    /// Day of the last INIT after 03:00. `None` after a cold boot.
    pub last_init_day: Option<Date>,
    /// State hash of the frame on the panel. `None` when unknown.
    pub shown_hash: Option<u64>,
}

/// One refresh step: an area and a waveform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// Panel area.
    pub area: Area,
    /// Waveform.
    pub mode: RefreshMode,
}

/// The steps to run, in order, and the new counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshPlan {
    /// Steps; empty means no refresh.
    pub steps: Vec<Step>,
    /// Counters after the steps.
    pub counters: RefreshCounters,
}

/// Plans the refresh of a new frame with state hash `hash`.
///
/// Rules, first match wins:
/// 1. Same state hash as the frame on the panel: no refresh.
/// 2. First refresh at or after 03:00 on a day without INIT: INIT, then full GC16.
/// 3. New month, new data, boot, leaving the payment list, idle return or a new QR: full GC16.
/// 4. No damage: no refresh.
/// 5. The `FULL_EVERY`th partial since the last full: full GC16 instead.
/// 6. Press: DU on the damage areas. View change: one GC16 step per damage area (`ESPHome`).
///    Timer: GC16 on the damage areas.
#[must_use]
pub fn refresh_plan(
    damage: &[Area],
    counters: &RefreshCounters,
    reason: RefreshReason,
    now: LocalTime,
    hash: u64,
) -> RefreshPlan {
    if counters.shown_hash == Some(hash) {
        return RefreshPlan {
            steps: Vec::new(),
            counters: *counters,
        };
    }
    let shown = RefreshCounters {
        shown_hash: Some(hash),
        ..*counters
    };
    if needs_daily_init(counters, now) {
        let steps = alloc::vec![
            step(Area::FULL, RefreshMode::Init),
            step(Area::FULL, RefreshMode::Gc16)
        ];
        return full(
            steps,
            RefreshCounters {
                last_init_day: Some(now.date),
                ..shown
            },
        );
    }
    if matches!(
        reason,
        RefreshReason::NewData
            | RefreshReason::MonthChange
            | RefreshReason::Boot
            | RefreshReason::LeavePaymentList
            | RefreshReason::IdleReturn
            | RefreshReason::NewQr
    ) {
        return full(alloc::vec![step(Area::FULL, RefreshMode::Gc16)], shown);
    }
    if damage.is_empty() {
        return RefreshPlan {
            steps: Vec::new(),
            counters: *counters,
        };
    }
    if counters.partials.saturating_add(1) >= FULL_EVERY {
        return full(alloc::vec![step(Area::FULL, RefreshMode::Gc16)], shown);
    }
    // ViewChange and Timer: one GC16 step per damage area (ESPHome path, issue 212).
    let steps = match reason {
        RefreshReason::Press => damage.iter().map(|a| step(*a, RefreshMode::Du)).collect(),
        _ => damage.iter().map(|a| step(*a, RefreshMode::Gc16)).collect(),
    };
    RefreshPlan {
        steps,
        counters: RefreshCounters {
            partials: counters.partials + 1,
            ..shown
        },
    }
}

/// True when this is the first refresh at or after 03:00 on a day that had no INIT yet.
#[must_use]
pub fn needs_daily_init(counters: &RefreshCounters, now: LocalTime) -> bool {
    now.hour >= DAILY_INIT_HOUR && counters.last_init_day.is_none_or(|day| day < now.date)
}

fn step(area: Area, mode: RefreshMode) -> Step {
    Step { area, mode }
}

fn full(steps: Vec<Step>, counters: RefreshCounters) -> RefreshPlan {
    RefreshPlan {
        steps,
        counters: RefreshCounters {
            partials: 0,
            ..counters
        },
    }
}
