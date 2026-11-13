//! Refresh policy (ADR 0004): which panel areas to refresh, and with which waveform.
//!
//! [`refresh_plan`] is a pure function. The firmware keeps the [`RefreshCounters`] that the
//! plan returns (RTC memory) and passes them back on the next call.

#[cfg(test)]
mod tests;

use alloc::vec::Vec;

use crate::contract::Date;
use crate::framebuffer::{AREA_COST_PX, Area};

/// After this many partial refreshes, a full GC16 is due. The idle loop runs it
/// ([`idle_full_plan`]); a tap stays on the partial path (issue 246).
pub const FULL_EVERY: u8 = 5;
/// Hard limit for taps with no idle time between them: the partial that would be the
/// `FULL_LIMIT`th since the last full is a full GC16 instead. This limits the ghosting.
pub const FULL_LIMIT: u8 = 2 * FULL_EVERY;
/// Time with no input, in milliseconds, before the idle loop runs a due full GC16. It is
/// longer than [`crate::input::INVERT_MS`], so a pressed control is restored before.
pub const IDLE_FULL_MS: u64 = 5000;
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
/// 5. The [`FULL_LIMIT`]th partial since the last full: full GC16 instead. From
///    [`FULL_EVERY`] partials, a full is due ([`full_due`]); the idle loop runs it with
///    [`idle_full_plan`], so a usual tap stays on the partial path (issue 246).
/// 6. Press: DU on the merged damage. View change and timer: GC16 on the merged damage
///    ([`merge_damage`]).
#[must_use]
pub fn refresh_plan(
    damage: &[Area],
    counters: &RefreshCounters,
    reason: RefreshReason,
    now: LocalTime,
    hash: u64,
) -> RefreshPlan {
    if counters.shown_hash == Some(hash) {
        return unchanged(*counters);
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
        return full_gc16(shown);
    }
    if damage.is_empty() {
        return unchanged(*counters);
    }
    if counters.partials.saturating_add(1) >= FULL_LIMIT {
        return full_gc16(shown);
    }
    let merged = merge_damage(damage);
    let steps = match reason {
        RefreshReason::Press => merged.iter().map(|a| step(*a, RefreshMode::Du)).collect(),
        _ => merged.iter().map(|a| step(*a, RefreshMode::Gc16)).collect(),
    };
    RefreshPlan {
        steps,
        counters: RefreshCounters {
            partials: counters.partials.saturating_add(1),
            ..shown
        },
    }
}

/// True when the panel had [`FULL_EVERY`] or more partial refreshes since the last full GC16.
#[must_use]
pub fn full_due(counters: &RefreshCounters) -> bool {
    counters.partials >= FULL_EVERY
}

/// The deferred full GC16 of the frame on the panel (issue 246), after `quiet_ms` with no
/// input. When a full is due and the device was idle for [`IDLE_FULL_MS`]: one full GC16
/// step, and the partial counter goes back to 0. Else no steps and the same counters. The
/// shown hash does not change, because the frame is the same.
#[must_use]
pub fn idle_full_plan(counters: &RefreshCounters, quiet_ms: u64) -> RefreshPlan {
    if quiet_ms >= IDLE_FULL_MS && full_due(counters) {
        full_gc16(*counters)
    } else {
        unchanged(*counters)
    }
}

/// The display steps for a batch of loaded steps (issue 236): one bounding rectangle for
/// each waveform, in the order of the first use.
///
/// The firmware loads each area of `steps` (only the changed bytes go over SPI). Then it
/// starts one display for each step of this result. The controller ran the displays of 4
/// areas one after the other, and each waveform took about 1 s. One rectangle needs one
/// waveform. The image buffer of the controller holds the frame on the panel, so the pixels
/// between the loaded areas are correct. The x edges stay aligned to 4 pixels.
#[must_use]
pub fn display_steps(steps: &[Step]) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    for s in steps {
        match out.iter_mut().find(|shown| shown.mode == s.mode) {
            Some(shown) => shown.area = union_area(shown.area, s.area),
            None => out.push(*s),
        }
    }
    out
}

/// Drops a rectangle that another one contains, then merges pairs when the union adds not
/// more than [`AREA_COST_PX`] pixels to the two areas (issue 251).
///
/// The steps are load areas: the firmware starts one display for each waveform
/// ([`display_steps`]), so a merge saves only the setup time of one load. Issue 214 merged
/// same-column pairs up to a 25 % larger union, because each step was one waveform then.
/// On live data that joined all row-diff bands of the right column into one box.
#[must_use]
pub fn merge_damage(areas: &[Area]) -> Vec<Area> {
    let mut out = drop_contained(areas);
    loop {
        match merge_one_pair(&out) {
            Some(next) => out = next,
            None => return out,
        }
    }
}

/// Keeps the areas that no other area contains. Of equal areas, the first stays.
fn drop_contained(areas: &[Area]) -> Vec<Area> {
    areas
        .iter()
        .copied()
        .enumerate()
        .filter(|&(i, a)| {
            !areas
                .iter()
                .enumerate()
                .any(|(j, &b)| contains_area(b, a) && (b != a || j < i))
        })
        .map(|(_, a)| a)
        .collect()
}

fn merge_one_pair(areas: &[Area]) -> Option<Vec<Area>> {
    for (i, &a) in areas.iter().enumerate() {
        for (j, &b) in areas.iter().enumerate().skip(i + 1) {
            if !should_merge(a, b) {
                continue;
            }
            let mut next = Vec::with_capacity(areas.len().saturating_sub(1));
            for (k, &area) in areas.iter().enumerate() {
                if k == i {
                    next.push(union_area(a, b));
                } else if k != j {
                    next.push(area);
                }
            }
            return Some(next);
        }
    }
    None
}

fn should_merge(a: Area, b: Area) -> bool {
    let sum = area_pixels(a).saturating_add(area_pixels(b));
    let union = area_pixels(union_area(a, b));
    union.saturating_sub(sum) <= AREA_COST_PX
}

fn contains_area(outer: Area, inner: Area) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && area_right(outer) >= area_right(inner)
        && area_bottom(outer) >= area_bottom(inner)
}

fn union_area(a: Area, b: Area) -> Area {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = area_right(a).max(area_right(b));
    let y1 = area_bottom(a).max(area_bottom(b));
    Area {
        x: x0,
        y: y0,
        w: u16::try_from(x1.saturating_sub(u32::from(x0))).unwrap_or(u16::MAX),
        h: u16::try_from(y1.saturating_sub(u32::from(y0))).unwrap_or(u16::MAX),
    }
}

fn area_right(a: Area) -> u32 {
    u32::from(a.x).saturating_add(u32::from(a.w))
}

fn area_bottom(a: Area) -> u32 {
    u32::from(a.y).saturating_add(u32::from(a.h))
}

fn area_pixels(a: Area) -> u32 {
    u32::from(a.w).saturating_mul(u32::from(a.h))
}

/// True when this is the first refresh at or after 03:00 on a day that had no INIT yet.
#[must_use]
pub fn needs_daily_init(counters: &RefreshCounters, now: LocalTime) -> bool {
    now.hour >= DAILY_INIT_HOUR && counters.last_init_day.is_none_or(|day| day < now.date)
}

fn step(area: Area, mode: RefreshMode) -> Step {
    Step { area, mode }
}

/// No steps, and the same counters.
fn unchanged(counters: RefreshCounters) -> RefreshPlan {
    RefreshPlan {
        steps: Vec::new(),
        counters,
    }
}

fn full_gc16(counters: RefreshCounters) -> RefreshPlan {
    full(alloc::vec![step(Area::FULL, RefreshMode::Gc16)], counters)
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
