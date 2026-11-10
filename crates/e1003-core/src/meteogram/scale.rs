//! Geometry and scales of the meteogram. All values are integer pixels in frame coordinates.

use crate::contract::HourlyEntry;
use crate::layout::Rect;
use crate::slot::SLOT;

/// Margin between the slot edge and the chart.
pub const MARGIN: i32 = 24;
/// Space left of the plot for the min and max labels (spec 6.14).
pub const LEFT: i32 = 100;
/// Top of the plot, measured from the top of the slot (weather icons are above it).
pub const TOP: i32 = 80;
/// Height of the plot.
pub const PLOT_H: i32 = 300;
/// Space between the plot edge and the temperature line, so the line stays inside the plot.
pub const PAD: i32 = 6;
/// Widest hour cell.
pub const MAX_CELL: i32 = 40;
/// Precipitation at full bar height in hundredths of a millimetre (spec 6.14: 2 mm/h).
pub const PRECIP_FULL: u16 = 200;
/// Entries between two weather icons.
pub const ICON_STEP: usize = 3;
/// Hours between two hour labels.
pub const LABEL_HOURS: u8 = 6;

/// The plot rectangle: the baseline is its bottom edge.
pub const PLOT: Rect = Rect::new(
    SLOT.x + MARGIN + LEFT,
    SLOT.y + TOP,
    SLOT.w - 2 * MARGIN - LEFT,
    PLOT_H,
);

/// Lowest and highest temperature in tenths of a degree. A flat series gets one degree on
/// each side, so the scale never has zero height.
#[must_use]
pub fn temp_range(hours: &[HourlyEntry]) -> (i16, i16) {
    let lo = hours.iter().map(|h| h.temp_tenths).min().unwrap_or(0);
    let hi = hours.iter().map(|h| h.temp_tenths).max().unwrap_or(0);
    if lo == hi {
        (lo.saturating_sub(10), hi.saturating_add(10))
    } else {
        (lo, hi)
    }
}

/// Precipitation at full bar height: 2 mm, or the largest value when it is more.
#[must_use]
pub fn precip_full(hours: &[HourlyEntry]) -> u16 {
    let top = hours.iter().map(|h| h.precip_hundredths).max().unwrap_or(0);
    top.max(PRECIP_FULL)
}

/// Row of a temperature. The lowest value is at the bottom of the padded plot.
#[must_use]
pub fn temp_y(temp: i16, (lo, hi): (i16, i16)) -> i32 {
    let span = i32::from(hi) - i32::from(lo);
    let height = PLOT_H - 2 * PAD;
    let up = (i32::from(temp) - i32::from(lo)).clamp(0, span.max(1)) * height / span.max(1);
    PLOT.y + PLOT_H - PAD - up
}

/// Height of a precipitation bar in px.
#[must_use]
pub fn bar_height(precip: u16, full: u16) -> i32 {
    let value = i32::from(precip.min(full));
    value * (PLOT_H - PAD) / i32::from(full.max(1))
}

/// Width of one hour cell for `count` entries.
#[must_use]
pub fn cell_width(count: usize) -> i32 {
    let count = i32::try_from(count.max(1)).unwrap_or(i32::MAX);
    (PLOT.w / count).clamp(1, MAX_CELL)
}

/// Column of the centre of entry `index`.
#[must_use]
pub fn centre_x(index: usize, count: usize) -> i32 {
    let cell = cell_width(count);
    let index = i32::try_from(index).unwrap_or(0);
    PLOT.x + index * cell + cell / 2
}

/// Whole degrees of a value in tenths, half away from zero.
#[must_use]
pub fn whole_degrees(tenths: i16) -> i16 {
    let t = i32::from(tenths);
    let half = if t < 0 { -5 } else { 5 };
    i16::try_from((t + half) / 10).unwrap_or(0)
}
