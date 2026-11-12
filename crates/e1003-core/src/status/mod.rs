//! Status bar values and the app state hash (PRD D8).
//!
//! The status bar shows the offline and stale icons left of the weather button (only when
//! active) and the battery with its percent on the right (UI spec v6.0, sections 3.1 and
//! 6.13). Icons stay at least [`PANEL_MARGIN`] from the panel edge and from the weather
//! button. The state hash tells the firmware if the screen already shows the current state,
//! so it can skip a refresh.

#[cfg(test)]
mod tests;

pub mod chips;

use alloc::format;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::contract::{Date, Month};
use crate::framebuffer::{FrameBuffer, WIDTH};
use crate::icons::{self, Icon, Style};
use crate::layout::{QUOTE_CHIP, Rect};
use crate::text::{self, Align, FontId};

/// Data older than this is stale (24 h, as the old firmware).
pub const STALE_AFTER_S: i64 = 24 * 60 * 60;
/// Battery below this percentage is low.
pub const LOW_BATTERY_PERCENT: u8 = 20;
/// Cell voltage of an empty battery, mV (0 %).
pub const EMPTY_MV: u16 = 3300;
/// Cell voltage of a full battery, mV (100 %).
pub const FULL_MV: u16 = 4200;
/// Cell voltage at or below this is unknown (no pack or a bad read).
pub const MIN_BATTERY_MV: u16 = 2500;
/// Number of ADC samples per boot read; the median is used.
pub const BATTERY_SAMPLE_COUNT: usize = 8;
/// Clear gap from the panel edge and from other top-bar items.
pub const PANEL_MARGIN: i32 = 24;
/// Size of a status icon (offline, stale). At least 56 px for a 1 m read.
pub const ICON_SIZE: u16 = 56;
/// Gap between status icons.
pub const ICON_GAP: i32 = 12;
/// Top of the status icons (panel top margin).
pub const ICON_TOP: i32 = PANEL_MARGIN;
/// Right end of the status icon row (left of the quote chip by [`PANEL_MARGIN`]).
pub const ICON_RIGHT: i32 = QUOTE_CHIP.x - PANEL_MARGIN;
/// Battery icon width (grid 72 x 32, body 64 x 32).
pub const BATTERY_ICON_W: u16 = 72;
/// Battery icon height.
pub const BATTERY_ICON_H: u16 = 32;
/// Battery body width inside the icon.
pub const BATTERY_BODY_W: u16 = 64;
/// Battery body height inside the icon.
pub const BATTERY_BODY_H: u16 = 32;
/// Gap between the percent label and the battery icon.
pub const BATTERY_TEXT_GAP: i32 = 8;
/// Left edge of the battery icon (right margin [`PANEL_MARGIN`]).
#[allow(clippy::cast_possible_truncation)] // WIDTH and icon sizes fit in i32.
pub const BATTERY_X: i32 = WIDTH as i32 - PANEL_MARGIN - BATTERY_ICON_W as i32;
/// Top of the battery icon, centred on the status icon row.
#[allow(clippy::cast_possible_truncation)] // Icon sizes fit in i32.
pub const BATTERY_TOP: i32 = ICON_TOP + (ICON_SIZE as i32 - BATTERY_ICON_H as i32) / 2;
/// Font of the battery percent (at least 32 px).
pub const BATTERY_PERCENT_FONT: FontId = FontId::Day;

/// Battery charge from the cell voltage: linear from 3.3 V (0 %) to 4.2 V (100 %), rounded.
/// `None` when there is no reading yet (0 mV).
#[must_use]
pub fn battery_percent(mv: u16) -> Option<u8> {
    if mv == 0 {
        return None;
    }
    let above = u32::from(mv.clamp(EMPTY_MV, FULL_MV) - EMPTY_MV);
    let span = u32::from(FULL_MV - EMPTY_MV);
    u8::try_from((above * 100 + span / 2) / span).ok()
}

/// Divider factor of the battery sense: the pin sees half of the cell voltage.
pub const DIVIDER_FACTOR: u16 = 2;
/// Voltage at the ADC pin when the cell is empty ([`EMPTY_MV`] / [`DIVIDER_FACTOR`]).
pub const EMPTY_PIN_MV: u16 = EMPTY_MV / DIVIDER_FACTOR;
/// Pin readings below this are noise or an ADC before it is ready. Do not show 0 % for these.
pub const MIN_PIN_MV: u16 = 200;

/// Cell voltage in mV from the pin reading and [`DIVIDER_FACTOR`].
#[must_use]
pub fn battery_mv_from_pin(pin_mv: u16) -> u16 {
    pin_mv.saturating_mul(DIVIDER_FACTOR)
}

/// Median of [`BATTERY_SAMPLE_COUNT`] pin readings in mV.
#[must_use]
pub fn median_pin_mv(mut samples: [u16; BATTERY_SAMPLE_COUNT]) -> u16 {
    samples.sort_unstable();
    let [_, _, _, lo, hi, _, _, _] = samples;
    u16::try_from(u32::midpoint(u32::from(lo), u32::from(hi))).unwrap_or(lo)
}

/// Battery charge from the voltage at the ADC pin, in mV. The divider halves the cell
/// voltage, so the pin value is multiplied by [`DIVIDER_FACTOR`] first.
/// `None` when the pin is too low to trust or the cell is below [`MIN_BATTERY_MV`].
/// 0 % only when the cell is at or below [`EMPTY_MV`].
#[must_use]
pub fn battery_percent_from_pin(pin_mv: u16) -> Option<u8> {
    if pin_mv < MIN_PIN_MV {
        return None;
    }
    let bat_mv = battery_mv_from_pin(pin_mv);
    if bat_mv < MIN_BATTERY_MV {
        return None;
    }
    battery_percent(bat_mv)
}

/// Wi-Fi signal parts (0 to 4) from the RSSI in dBm.
#[must_use]
pub fn wifi_bars(rssi_dbm: i8) -> u8 {
    match rssi_dbm {
        -55..=i8::MAX => 4,
        -67..=-56 => 3,
        -75..=-68 => 2,
        -85..=-76 => 1,
        _ => 0,
    }
}

/// Which status icons show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StatusIcons {
    /// No network.
    pub offline: bool,
    /// The shown data is older than [`STALE_AFTER_S`].
    pub stale: bool,
    /// The battery is below [`LOW_BATTERY_PERCENT`].
    pub low_battery: bool,
}

/// Inputs of the status icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StatusInput {
    /// No network now.
    pub offline: bool,
    /// Age of the shown data in seconds; `None` when there is no data.
    pub data_age_s: Option<i64>,
    /// Battery charge, `None` when unknown.
    pub battery: Option<u8>,
}

/// True when the charge is below [`LOW_BATTERY_PERCENT`].
#[must_use]
pub fn is_low_battery(percent: u8) -> bool {
    percent < LOW_BATTERY_PERCENT
}

/// The status icons for the inputs. No icon when all is well.
#[must_use]
pub fn status_icons(input: StatusInput) -> StatusIcons {
    StatusIcons {
        offline: input.offline,
        stale: input.data_age_s.is_some_and(|age| age > STALE_AFTER_S),
        low_battery: input.battery.is_some_and(is_low_battery),
    }
}

/// Offline and stale each use one slot left of the quote chip.
const STATUS_ICON_SLOTS: i32 = 2;

/// Draws the status icons and the battery with its percent. Inactive icons are not drawn.
///
/// When `icons.low_battery` is set, the battery row uses the outlined warning mark.
/// Clears the icon slots and the battery row first so a partial redraw does not blend text
/// onto old pixels (issue 229).
pub fn draw_status<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    icons: StatusIcons,
    battery: Option<u8>,
) {
    clear_status_icon_slots(fb);
    clear_battery_row(fb);
    let shown = [(icons.offline, Icon::Offline), (icons.stale, Icon::Stale)];
    let active = shown.iter().filter(|(on, _)| *on).map(|(_, icon)| *icon);
    for (slot, icon) in (0i32..).zip(active) {
        let _ = icons::draw(
            fb,
            icon,
            Point::new(icon_x(slot), ICON_TOP),
            ICON_SIZE,
            Style::NORMAL,
        );
    }
    if let Some(percent) = battery {
        draw_battery_row(fb, percent, icons.low_battery);
    }
}

fn clear_status_icon_slots<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>) {
    let side = i32::from(ICON_SIZE);
    for slot in 0..STATUS_ICON_SLOTS {
        let area = Rect::new(icon_x(slot), ICON_TOP, side, side);
        let _ = fb.fill_solid(&area.rectangle(), Gray4::WHITE);
    }
}

/// Percent label (wide enough for `"100"`) and the battery icon.
///
/// Top is [`ICON_TOP`] so glyph pixels above [`BATTERY_TOP`] are cleared too.
fn clear_battery_row<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>) {
    let label_w = i32::try_from(text::measure(BATTERY_PERCENT_FONT, "100")).unwrap_or(0);
    let row_h = i32::from(BATTERY_ICON_H).max(i32::from(text::px(BATTERY_PERCENT_FONT)));
    let x = BATTERY_X - BATTERY_TEXT_GAP - label_w;
    let w = BATTERY_X + i32::from(BATTERY_ICON_W) - x;
    let _ = fb.fill_solid(
        &Rect::new(x, ICON_TOP, w, BATTERY_TOP + row_h - ICON_TOP).rectangle(),
        Gray4::WHITE,
    );
}

/// Battery icon and percent label to the left of the icon.
fn draw_battery_row<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    percent: u8,
    low_battery: bool,
) {
    let _ = icons::draw(
        fb,
        battery_icon(percent, low_battery),
        Point::new(BATTERY_X, BATTERY_TOP),
        BATTERY_ICON_W,
        Style::NORMAL,
    );
    let label = format!("{percent}");
    let label_w = i32::try_from(text::measure(BATTERY_PERCENT_FONT, &label)).unwrap_or(0);
    let mid_y = BATTERY_TOP + i32::from(BATTERY_ICON_H) / 2;
    let baseline = text::centre_baseline(BATTERY_PERCENT_FONT, mid_y);
    let _ = text::draw_text(
        fb,
        BATTERY_PERCENT_FONT,
        Point::new(BATTERY_X - BATTERY_TEXT_GAP - label_w, baseline),
        Align::Left,
        Gray4::BLACK,
        &label,
    );
}

/// Battery icon for the charge. `low_battery` selects the outlined warning mark.
fn battery_icon(percent: u8, low_battery: bool) -> Icon {
    Icon::Battery {
        percent,
        low: low_battery,
    }
}

/// Left edge of the status icon in `slot`. Slot 0 is the right-most.
#[must_use]
pub fn icon_x(slot: i32) -> i32 {
    ICON_RIGHT - i32::from(ICON_SIZE) - slot * (i32::from(ICON_SIZE) + ICON_GAP)
}

/// What the screen shows. Two equal hashes mean the same screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppState {
    /// Shown month.
    pub month: Month,
    /// Today (local date).
    pub today: Date,
    /// Selected day.
    pub selected: Date,
    /// [`fnv1a`] of the data body that the screen shows.
    pub data_hash: u64,
    /// Status icons.
    pub icons: StatusIcons,
    /// Battery charge. Not in the hash: it is unknown at boot and changes slowly.
    pub battery: Option<u8>,
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a 64 of the bytes, continuing from `hash` (start with [`fnv1a`]).
#[must_use]
pub fn fnv1a_from(hash: u64, bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(hash, |h, b| (h ^ u64::from(*b)).wrapping_mul(FNV_PRIME))
}

/// FNV-1a 64 of the bytes.
#[must_use]
pub fn fnv1a(bytes: &[u8]) -> u64 {
    fnv1a_from(FNV_OFFSET, bytes)
}

/// The hash of the shown state: month, today, selected day, data hash, and the
/// offline and stale icons. The battery and the low-battery flag are not in it.
#[must_use]
pub fn state_hash(state: &AppState) -> u64 {
    let date = |d: Date| {
        let [y0, y1] = d.year.to_le_bytes();
        [y0, y1, d.month, d.day]
    };
    let [y0, y1] = state.month.year.to_le_bytes();
    let flags = u8::from(state.icons.offline) | (u8::from(state.icons.stale) << 1);
    let mut h = fnv1a(&[y0, y1, state.month.month]);
    h = fnv1a_from(h, &date(state.today));
    h = fnv1a_from(h, &date(state.selected));
    h = fnv1a_from(h, &[flags]);
    fnv1a_from(h, &state.data_hash.to_le_bytes())
}
