//! Wake, boot and sleep decisions (issue 022). Pure code; the firmware does the sleep calls.
//!
//! Boot rules (as the old `boot_cache`): without a valid clock or a cache of the current month,
//! wait for the network. When the panel already shows the state and the cache is fresh, only
//! wait for touch. Else draw the cache at once, then fetch.
//!
//! The [`RefreshCounters`] stay over deep sleep as [`STATE_BYTES`] bytes ([`encode_state`]).

#[cfg(test)]
mod tests;

use crate::contract::{Date, Month};
use crate::refresh_policy::RefreshCounters;

/// Timer wake period, in seconds (30 min).
pub const WAKE_EVERY_S: u64 = 30 * 60;
/// Awake time after the last input, in seconds (PRD D14).
pub const IDLE_S: u64 = 120;
/// A cache younger than this is fresh, in seconds (as `boot_cache`).
pub const FRESH_S: u64 = 3600;

/// Why the chip started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    /// Power on or reset: the panel content is unknown.
    PowerOn,
    /// The 30 min timer.
    Timer,
    /// A button (EXT1).
    Button,
    /// Any other cause.
    Other,
}

/// What to do at boot, before Wi-Fi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootAction {
    /// No usable cache: wait for Wi-Fi and the fetch, then draw.
    WaitForNetwork,
    /// Draw the cache now, then fetch.
    DrawCache,
    /// The panel shows this state and the cache is fresh: no draw, wait for touch.
    TouchOnly,
}

/// The cache header that the boot plan needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheInfo {
    /// Month of the cached data.
    pub month: Month,
    /// Unix time (UTC seconds) of the fetch; 0 means never.
    pub last_good: u64,
}

/// Inputs of [`boot_plan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootInput {
    /// Why the chip started.
    pub wake: Wake,
    /// Local date; `None` when the RTC time is not valid.
    pub today: Option<Date>,
    /// Unix time now (UTC seconds), from the RTC.
    pub now: u64,
    /// The cache header, when the cache decodes.
    pub cache: Option<CacheInfo>,
    /// State hash of the cached data for today.
    pub state_hash: u64,
    /// Kept counters (shown hash).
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
    /// Draw the cache from NVS before Wi-Fi starts.
    DrawCache,
    /// Connect, SNTP and fetch on Wi-Fi.
    WifiUse,
    /// Stop Wi-Fi before a long display refresh (modem sleep must be off).
    WifiOff,
    /// Draw the home screen after the fetch: always for [`BootAction::WaitForNetwork`], and for
    /// [`BootAction::DrawCache`] when the fetched body hash differs from the cache (issue 126).
    DrawAfterFetch,
    /// The daily OTA check. It starts Wi-Fi again and stops it at the end. It comes after the
    /// boot draw: one OTA GET can wait up to 60 s, so it must not delay the fresh data (issue 119).
    Ota,
    /// Poll buttons and touch until deep sleep.
    Idle,
}

/// The fixed phase order for a [`BootAction`] before the fetch outcome is known.
///
/// Same as [`boot_phases_for`] with `body_changed = false`. After a fetch, use
/// [`boot_phases_for`] so a [`BootAction::DrawCache`] boot can insert
/// [`BootPhase::DrawAfterFetch`] when the body hash changed (issue 126).
///
/// The firmware must stop Wi-Fi before any [`BootPhase::DrawAfterFetch`] step and
/// before [`BootPhase::Idle`].
#[must_use]
pub const fn boot_phases(plan: BootAction) -> &'static [BootPhase] {
    boot_phases_for(plan, false)
}

/// Phase order for `plan` after the fetch outcome is known.
///
/// When `plan` is [`BootAction::DrawCache`] and `body_changed` is true, the order includes
/// [`BootPhase::DrawAfterFetch`] after Wi-Fi off and before OTA. Same hash keeps the panel
/// as the cache draw; no second paint. Other plans ignore `body_changed`.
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

/// True when `earlier` comes before `later` in `phases`, or when either phase is absent.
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

/// Size of the kept state.
pub const STATE_BYTES: usize = 16;
/// First byte of the kept state (version 1).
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
