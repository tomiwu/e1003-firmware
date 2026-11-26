#[cfg(test)]
mod tests;

use alloc::vec::Vec;

use crate::contract::Date;
use crate::framebuffer::Area;

pub const FULL_EVERY: u8 = 5;
pub const FULL_LIMIT: u8 = 2 * FULL_EVERY;
pub const IDLE_FULL_MS: u64 = 5000;
pub const DAILY_INIT_HOUR: u8 = 3;

/// Waveform of one refresh step. The firmware maps it to the driver mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshMode {
    Init,
    Du,
    Gl16,
    Gc16,
}

/// Why the screen changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshReason {
    Press,
    ViewChange,
    NewData,
    MonthChange,
    Timer,
    Boot,
    LeavePaymentList,
    IdleReturn,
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
    pub date: Date,
    pub hour: u8,
    pub minute: u8,
}

/// State that the policy keeps between refreshes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefreshCounters {
    pub partials: u8,
    pub last_init_day: Option<Date>,
    pub shown_hash: Option<u64>,
}

/// One refresh step: an area and a waveform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub area: Area,
    pub mode: RefreshMode,
}

/// The steps to run, in order, and the new counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshPlan {
    pub steps: Vec<Step>,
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
///    (issue 214: drop contained areas; merge when the union is at most 25 % larger).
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
    if is_full_reason(reason) {
        return full_gc16(shown);
    }
    if damage.is_empty() {
        return unchanged(*counters);
    }
    if counters.partials.saturating_add(1) >= FULL_LIMIT {
        return full_gc16(shown);
    }
    RefreshPlan {
        steps: partial_steps(damage, reason),
        counters: RefreshCounters {
            partials: counters.partials.saturating_add(1),
            ..shown
        },
    }
}

/// The tap feedback (issue 335): DU on the merged damage of the touched element. The
/// firmware shows it before it draws the final frame. The counters do not change: the
/// final update of [`tap_plan`] counts the tap.
#[must_use]
pub fn feedback_steps(damage: &[Area]) -> Vec<Step> {
    partial_steps(damage, RefreshReason::Press)
}

/// Plans the final update of a tap (issue 335): one partial update of all the changed areas,
/// never a full refresh.
///
/// Rules:
/// 1. Same state hash as the frame on the panel: no refresh, same counters.
/// 2. Rule 6 of [`refresh_plan`] on `damage`: the firmware loads each area and shows them
///    in one display rectangle ([`display_steps`]). No damage: no step.
/// 3. A tap that needs a full (leaving the list, a new QR, the partial limit, the daily
///    INIT) gets a partial too. The full becomes due ([`full_due`]), and the idle loop runs
///    it with [`idle_full_plan`]. The daily INIT stays for the next full plan.
#[must_use]
pub fn tap_plan(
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
    if damage.is_empty() {
        return unchanged(shown);
    }
    RefreshPlan {
        steps: partial_steps(damage, reason),
        counters: RefreshCounters {
            partials: tap_partials(counters, reason, now),
            ..shown
        },
    }
}

/// The partial counter after a tap. A tap that needs a full makes the full due.
fn tap_partials(counters: &RefreshCounters, reason: RefreshReason, now: LocalTime) -> u8 {
    let partials = counters.partials.saturating_add(1);
    if needs_full(counters, reason, now) {
        partials.max(FULL_EVERY)
    } else {
        partials
    }
}

/// True when [`refresh_plan`] gives a full refresh for a frame with damage.
fn needs_full(counters: &RefreshCounters, reason: RefreshReason, now: LocalTime) -> bool {
    needs_daily_init(counters, now)
        || is_full_reason(reason)
        || counters.partials.saturating_add(1) >= FULL_LIMIT
}

fn is_full_reason(reason: RefreshReason) -> bool {
    matches!(
        reason,
        RefreshReason::NewData
            | RefreshReason::MonthChange
            | RefreshReason::Boot
            | RefreshReason::LeavePaymentList
            | RefreshReason::IdleReturn
            | RefreshReason::NewQr
    )
}

/// Rule 6 of [`refresh_plan`]: DU for a press, GC16 for the other reasons, on the merged
/// damage.
fn partial_steps(damage: &[Area], reason: RefreshReason) -> Vec<Step> {
    let mode = match reason {
        RefreshReason::Press => RefreshMode::Du,
        _ => RefreshMode::Gc16,
    };
    merge_damage(damage)
        .iter()
        .map(|a| step(*a, mode))
        .collect()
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

/// Drops a rectangle that another one contains, then merges same-column or same-row pairs
/// when the union area is not more than 25 % larger than the sum (issue 214).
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

/// Drops each area that another area contains. Of equal areas, the first stays.
fn drop_contained(areas: &[Area]) -> Vec<Area> {
    let mut unique: Vec<Area> = Vec::new();
    for a in areas {
        if !unique.contains(a) {
            unique.push(*a);
        }
    }
    unique
        .iter()
        .copied()
        .filter(|a| !unique.iter().any(|b| b != a && contains_area(*b, *a)))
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
    // Same column (shared left edge) or same row (shared top): issue 214.
    if a.x != b.x && a.y != b.y {
        return false;
    }
    let sum = area_pixels(a).saturating_add(area_pixels(b));
    let union = area_pixels(union_area(a, b));
    union.saturating_mul(4) <= sum.saturating_mul(5)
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
