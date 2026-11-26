#[cfg(test)]
mod tests;
#[cfg(test)]
mod wake_plan_tests;

pub mod wifi_kept;

use crate::contract::{Date, InfoSlotSchedule, Month};
use crate::refresh_policy::{LocalTime, RefreshCounters};
use crate::slot::next_rotation_change_min;

pub const WAKE_EVERY_S: u64 = 30 * 60;
pub const IDLE_S: u64 = 120;
pub const FRESH_S: u64 = 3600;

/// Seconds of deep sleep at `now`: [`WAKE_EVERY_S`], or less when a morning rotation
/// boundary (window start, step change or window end) comes first. At least 1 s, so a wake
/// on the boundary cannot spin. Minute resolution, as the rotation.
#[must_use]
pub fn next_wake_s(now: LocalTime, schedule: &InfoSlotSchedule) -> u64 {
    next_rotation_change_min(now, schedule)
        .map_or(WAKE_EVERY_S, |m| (u64::from(m) * 60).min(WAKE_EVERY_S))
        .max(1)
}

/// GPIO number of the right white ask button (deep sleep EXT1 wake, `bsp::BUTTON_RIGHT`).
pub const ASK_WAKE_GPIO: u32 = 4;

/// Bit in the EXT1 wake status mask for [`ASK_WAKE_GPIO`].
pub const ASK_WAKE_MASK: u32 = 1 << ASK_WAKE_GPIO;

/// Which EXT1 pin woke the chip, from `esp_sleep_get_ext1_wakeup_status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ext1WakeReason {
    /// Right white ask button (GPIO 4).
    AskButton,
    /// Mask is zero (not an EXTI pin wake, or no status).
    None,
    /// A pin other than GPIO 4, or an unrecognised combination.
    Unknown,
}

/// Maps the EXT1 wake pin mask from `esp_sleep_get_ext1_wakeup_status`.
#[must_use]
pub const fn ext1_wake_reason(mask: u32) -> Ext1WakeReason {
    match mask {
        0 => Ext1WakeReason::None,
        ASK_WAKE_MASK => Ext1WakeReason::AskButton,
        _ => Ext1WakeReason::Unknown,
    }
}

/// The boot log line for a recognised EXT1 wake reason (VA-N2c / issue 277).
#[must_use]
pub const fn ext1_wake_log_line(reason: Ext1WakeReason) -> Option<&'static str> {
    match reason {
        Ext1WakeReason::AskButton => Some("wake: ask-button"),
        Ext1WakeReason::None | Ext1WakeReason::Unknown => None,
    }
}

/// Why the chip started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    PowerOn,
    Timer,
    Button,
    Other,
}

/// What to do at boot, before Wi-Fi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootAction {
    WaitForNetwork,
    DrawCache,
    TouchOnly,
}

/// The cache header that the boot plan needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheInfo {
    pub month: Month,
    pub last_good: u64,
}

/// Inputs of [`boot_plan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootInput {
    pub wake: Wake,
    pub today: Option<Date>,
    pub now: u64,
    pub cache: Option<CacheInfo>,
    pub state_hash: u64,
    pub counters: RefreshCounters,
}

/// True when the cache was fetched less than [`FRESH_S`] ago. A fetch time in the future
/// (clock moved back) is not fresh.
#[must_use]
pub fn cache_fresh(last_good: u64, now: u64) -> bool {
    last_good > 0 && last_good <= now && now - last_good < FRESH_S
}

/// What to do at boot.
#[must_use]
pub fn boot_plan(input: &BootInput) -> BootAction {
    let (Some(today), Some(cache)) = (input.today, input.cache) else {
        return BootAction::WaitForNetwork;
    };
    if cache.last_good == 0 || cache.month != today.month() {
        return BootAction::WaitForNetwork;
    }
    let shown = input.wake != Wake::PowerOn && input.counters.shown_hash == Some(input.state_hash);
    if shown && cache_fresh(cache.last_good, input.now) {
        BootAction::TouchOnly
    } else {
        BootAction::DrawCache
    }
}

/// One phase of the first wake cycle. The firmware must follow this order (issue 105).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootPhase {
    DrawCache,
    WifiUse,
    WifiOff,
    DrawAfterFetch,
    Ota,
    Idle,
}

#[must_use]
pub const fn boot_phases(plan: BootAction) -> &'static [BootPhase] {
    boot_phases_for(plan, false)
}

#[must_use]
pub const fn boot_phases_for(plan: BootAction, body_changed: bool) -> &'static [BootPhase] {
    match plan {
        BootAction::WaitForNetwork => &[
            BootPhase::WifiUse,
            BootPhase::WifiOff,
            BootPhase::DrawAfterFetch,
            BootPhase::Ota,
            BootPhase::Idle,
        ],
        BootAction::DrawCache if body_changed => &[
            BootPhase::DrawCache,
            BootPhase::WifiUse,
            BootPhase::WifiOff,
            BootPhase::DrawAfterFetch,
            BootPhase::Ota,
            BootPhase::Idle,
        ],
        BootAction::DrawCache => &[
            BootPhase::DrawCache,
            BootPhase::WifiUse,
            BootPhase::WifiOff,
            BootPhase::Ota,
            BootPhase::Idle,
        ],
        BootAction::TouchOnly => &[
            BootPhase::WifiUse,
            BootPhase::WifiOff,
            BootPhase::Ota,
            BootPhase::Idle,
        ],
    }
}

/// True when a good fetch body hash differs from the cache body hash.
#[must_use]
pub fn fetch_body_changed(cache_hash: Option<u64>, fetch_hash: Option<u64>) -> bool {
    match (cache_hash, fetch_hash) {
        (Some(cache), Some(fetched)) => cache != fetched,
        _ => false,
    }
}

/// True when the boot cycle must paint after the fetch.
///
/// Reads the phase list from [`boot_phases_for`]: [`BootAction::WaitForNetwork`] always
/// includes [`BootPhase::DrawAfterFetch`]; [`BootAction::DrawCache`] only when the body
/// hash changed; [`BootAction::TouchOnly`] never.
///
/// A [`Wake::Timer`] wake always paints after the fetch so the lower widget returns to
/// the quote even when the payload hash is unchanged (issue 190).
#[must_use]
pub fn needs_draw_after_fetch(
    plan: BootAction,
    wake: Wake,
    cache_hash: Option<u64>,
    fetch_hash: Option<u64>,
) -> bool {
    if wake == Wake::Timer {
        return true;
    }
    boot_phases_for(plan, fetch_body_changed(cache_hash, fetch_hash))
        .contains(&BootPhase::DrawAfterFetch)
}

fn phase_before(phases: &[BootPhase], earlier: BootPhase, later: BootPhase) -> bool {
    match (
        phases.iter().position(|&p| p == earlier),
        phases.iter().position(|&p| p == later),
    ) {
        (Some(e), Some(l)) => e < l,
        _ => true,
    }
}

/// True when Wi-Fi is stopped before the post-fetch full refresh in `phases`.
#[must_use]
pub fn wifi_off_before_draw_after_fetch(phases: &[BootPhase]) -> bool {
    phase_before(phases, BootPhase::WifiOff, BootPhase::DrawAfterFetch)
}

/// True when the cache draw comes before Wi-Fi in `phases`.
#[must_use]
pub fn draw_cache_before_wifi(phases: &[BootPhase]) -> bool {
    phase_before(phases, BootPhase::DrawCache, BootPhase::WifiUse)
}

/// True when the OTA check comes after every boot draw in `phases` (issue 119).
#[must_use]
pub fn ota_after_draw(phases: &[BootPhase]) -> bool {
    phase_before(phases, BootPhase::DrawCache, BootPhase::Ota)
        && phase_before(phases, BootPhase::DrawAfterFetch, BootPhase::Ota)
}

/// True when the chip may go to deep sleep: [`IDLE_S`] after the last input (or boot).
#[must_use]
pub fn sleep_due(last_input_ms: u64, now_ms: u64) -> bool {
    now_ms.saturating_sub(last_input_ms) >= IDLE_S * 1000
}

pub const STATE_BYTES: usize = 16;
const STATE_MAGIC: u8 = 0xE1;

/// The counters as bytes: magic, partials, flags (bit 0 day, bit 1 hash), year (LE),
/// month, day, 0, hash (LE).
#[must_use]
pub fn encode_state(c: &RefreshCounters) -> [u8; STATE_BYTES] {
    let mut out = [0u8; STATE_BYTES];
    let day = c.last_init_day.unwrap_or(Date {
        year: 0,
        month: 0,
        day: 0,
    });
    let flags = u8::from(c.last_init_day.is_some()) | (u8::from(c.shown_hash.is_some()) << 1);
    let [y0, y1] = day.year.to_le_bytes();
    let head = [
        STATE_MAGIC,
        c.partials,
        flags,
        y0,
        y1,
        day.month,
        day.day,
        0,
    ];
    let (a, b) = out.split_at_mut(8);
    a.copy_from_slice(&head);
    b.copy_from_slice(&c.shown_hash.unwrap_or(0).to_le_bytes());
    out
}

/// Counters from bytes. Unknown or bad bytes give the cold-boot counters.
#[must_use]
pub fn decode_state(bytes: &[u8]) -> RefreshCounters {
    let Ok(&[magic, partials, flags, y0, y1, month, day, _, ref hash @ ..]) =
        <&[u8; STATE_BYTES]>::try_from(bytes)
    else {
        return RefreshCounters::default();
    };
    if magic != STATE_MAGIC {
        return RefreshCounters::default();
    }
    let date = Date {
        year: u16::from_le_bytes([y0, y1]),
        month,
        day,
    };
    let date_ok = (1..=12).contains(&month) && (1..=date.month().days()).contains(&day);
    let hash = u64::from_le_bytes(*hash);
    RefreshCounters {
        partials,
        last_init_day: (flags & 1 != 0 && date_ok).then_some(date),
        shown_hash: (flags & 2 != 0).then_some(hash),
    }
}
